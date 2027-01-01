//! The controls over Home's list: its order, the address book and its tags,
//! and the questions they ask.

use nsh_base::theme;
use nsh_core::prelude::*;
use orbitdesk_proto::book::{BookInfo, BookOp, TAG_COLORS};

use super::browse::{self, Ask};
use super::peers::{Sort, Tab};
use super::store::Store;
use crate::books::Which;
use crate::ui::{self, Entry, Icon, Look, theme as tokens};

/// The order of the list, and asking the network again.
pub fn list_tools(store: Store) -> impl IntoElement {
    let browse = store.browse;
    view()
        .flex_row()
        .flex_none()
        .gap_2()
        .child(ui::menu(
            ui::tip(
                ui::stage_toggle(Icon::Sort, || t!("home.list.sort"), || false, || {}),
                || t!("home.list.sort").into(),
            ),
            move || {
                Sort::ALL
                    .into_iter()
                    .map(|sort| {
                        Entry::toggle(t!(sort.key()), browse.sort.get_untracked() == sort, move || browse.sort.set(sort))
                    })
                    .collect()
            },
        ))
        .child(when(
            move || browse.tab.get() == Tab::Discovered,
            move || {
                ui::tip(
                    ui::stage_toggle(Icon::Spin, || t!("toolbar.refresh"), move || browse.scanning.get(), move || {
                        browse::scan(store)
                    })
                    .test_id("rescan"),
                    || t!("toolbar.refresh").into(),
                )
            },
        ))
}

/// The books to choose from: this computer's, then the server's.
fn book_choices(store: Store) -> Vec<(SharedString, SharedString)> {
    store.changes.get();
    let (list, me) = {
        let core = store.core();
        let st = core.state.lock().unwrap();
        (st.books.list.clone(), st.account.clone().unwrap_or_default())
    };
    let mut out = vec![(SharedString::from("local"), SharedString::from(t!("books.local").to_string()))];
    out.extend(list.iter().map(|b| (b.id.to_string().into(), book_label(b, &me).into())));
    out
}

/// A server book's name, with whose it is when it is someone else's.
fn book_label(b: &BookInfo, me: &str) -> String {
    if b.personal || b.owner == me {
        return b.name.clone();
    }
    let (book, owner) = (b.name.as_str(), b.owner.as_str());
    let words = if b.full {
        t!("books.sharedFull", book = book, owner = owner)
    } else if b.writable {
        t!("books.sharedWrite", book = book, owner = owner)
    } else {
        t!("books.sharedReadOnly", book = book, owner = owner)
    };
    words.to_string()
}

fn which_of(value: &str) -> Which {
    value.parse().map_or(Which::Local, Which::Server)
}

fn value_of(which: Which) -> SharedString {
    match which {
        Which::Local => "local".into(),
        Which::Server(id) => id.to_string().into(),
    }
}

/// Above the list while it shows an address book: which one, its tags and
/// adding to it.
pub fn book_bar(store: Store) -> impl IntoElement {
    let browse = store.browse;
    let shown = computed(move || store.shown_book());
    let writable = computed(move || shown.with(|s| s.2));
    let tags = computed(move || shown.with(|s| s.1.tags.clone()));
    let picker = ui::pick(
        || t!("books.title").into(),
        move || book_choices(store),
        move || value_of(shown.with(|s| s.0)),
        move |value| {
            browse.book.set(Some(which_of(value)));
            browse.unpick();
        },
    );
    let chips = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(each(
            move || tags.get(),
            |tag: &String| tag.clone(),
            move |tag: ReadSignal<String>, _| filter_chip(store, writable, tag.get_untracked()),
        ))
        .child(when(
            move || tags.with(|t| !t.is_empty()),
            move || {
                ui::chip(
                    || t!("tags.untagged").into(),
                    || theme().muted_foreground,
                    move || browse.untagged.get(),
                    move || browse.untagged.update(|u| *u = !*u),
                )
            },
        ))
        .child(when(
            move || tags.with(|t| t.is_empty()),
            // Onto two lines where the bar is narrow, rather than cut off.
            move || ui::note(|| t!("tags.none")).text_color(tokens::stage_muted).flex_shrink(1.0).min_w(px(0.0)),
        ));
    view()
        .relative()
        .pointer_events(PointerEvents::BoxNone)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(picker)
        .child(when(
            move || !writable.get(),
            move || ui::note(|| t!("books.readOnly")).text_color(tokens::stage_muted).test_id("read-only"),
        ))
        .child(scroll().flex_1().min_w(px(100.0)).max_h(px(72.0)).child(chips))
        // Together, so that one of them is never left on a line of its own.
        .child(
            view()
                .flex_row()
                .flex_none()
                .gap_2()
                .child(ui::menu(
                    ui::tip(
                        ui::stage_toggle(Icon::Tag, || t!("tags.title"), || false, || {}).test_id("tags-menu"),
                        || t!("tags.title").into(),
                    ),
                    move || tags_menu(store),
                ))
                .child(when(
                    move || writable.get(),
                    move || {
                        ui::tip(
                            ui::stage_toggle(Icon::Plus, || t!("peer.addToBook"), || false, move || {
                                browse.ask.set(Some(Ask::Add(None)))
                            })
                            .test_id("book-add"),
                            || t!("peer.addToBook").into(),
                        )
                    },
                )),
        )
}

fn tags_menu(store: Store) -> Vec<Entry> {
    let browse = store.browse;
    let (_, _, writable) = untracked(|| store.shown_book());
    let mut menu = Vec::new();
    if writable {
        menu.push(Entry::new(Icon::Plus, t!("tags.add"), move || browse.ask.set(Some(Ask::NewTag))));
    }
    if !browse.picked.get_untracked().is_empty() || browse.untagged.get_untracked() {
        menu.push(Entry::new(Icon::X, t!("tags.unselectAll"), move || browse.unpick()));
    }
    let all = store.cfg.with_untracked(|c| c.tag_and);
    menu.push(Entry::toggle(t!("tags.intersection"), all, move || store.change(|c| c.tag_and = !c.tag_and)));
    menu
}

/// A tag of the shown book; its menu changes it.
fn filter_chip(store: Store, writable: Memo<bool>, name: String) -> impl IntoElement {
    let browse = store.browse;
    let tag = stored(name);
    let chip = ui::chip(
        move || tag.get().into(),
        move || {
            let (_, book, _) = store.shown_book();
            ui::tag_color(&tag.get(), &book.tags, &book.colors)
        },
        move || browse.picked.with(|p| p.contains(&tag.get())),
        move || browse.toggle_tag(&tag.get()),
    );
    ui::context(chip, move || {
        if !writable.get_untracked() {
            return vec![Entry::Note(t!("books.readOnlyNotice").into())];
        }
        let ask = move |what: Ask| browse.ask.set(Some(what));
        vec![
            Entry::new(Icon::Pencil, t!("tags.rename"), move || ask(Ask::RenameTag(tag.get()))),
            Entry::new(Icon::Tag, t!("tags.changeColor"), move || ask(Ask::TagColor(tag.get()))),
            Entry::Separator,
            Entry::new(Icon::Trash, t!("tags.delete"), move || ask(Ask::RemoveTag(tag.get()))).destructive(),
        ]
    })
}

/// Cancel and the answer, at the bottom right.
fn actions(cancel: impl IntoElement, answer: impl IntoElement) -> View {
    view().flex_row().justify_end().gap_2().mt(px(8.0)).child(cancel).child(answer)
}

fn cancel(store: Store) -> impl IntoElement {
    ui::button(Look::Quiet, || t!("common.cancel"), move || store.browse.ask.set(None))
}

/// One dialog, up while the question is of this kind.
fn asked<C: IntoElement + 'static>(
    store: Store,
    is: fn(&Ask) -> bool,
    title: fn() -> String,
    content: impl Fn(Ask) -> C + Clone + 'static,
) -> impl IntoElement {
    let ask = store.browse.ask;
    ui::dialog(
        move || ask.with(|a| a.as_ref().is_some_and(is)),
        move || ask.set(None),
        move || title().into(),
        move || {
            // Made when the dialog opens, for the question as it is then.
            let question = ask.get_untracked();
            match question {
                Some(question) => view().child(content(question)),
                None => view(),
            }
        },
    )
}

fn pretty(id: &str) -> String {
    orbitdesk_proto::id::pretty(id)
}

/// Every dialog of Home's list; at most one is up.
pub fn dialogs(store: Store) -> View {
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(asked(store, |a| matches!(a, Ask::Rename(_)), || t!("peer.rename").to_string(), move |ask| {
            let Ask::Rename(id) = ask else { return view() };
            rename_form(store, id)
        }))
        .child(asked(store, |a| matches!(a, Ask::Remove(_)), || t!("peer.remove").to_string(), move |ask| {
            let Ask::Remove(id) = ask else { return view() };
            let words = pretty(&id);
            confirm(store, move || t!("id.removeConfirm", name = words), || t!("peer.remove"), move || {
                browse::forget(store, &id);
                store.browse.ask.set(None);
            })
        }))
        .child(asked(store, |a| matches!(a, Ask::Unbook(_)), || t!("peer.removeFromBook").to_string(), move |ask| {
            let Ask::Unbook(id) = ask else { return view() };
            let (which, _, _) = untracked(|| store.shown_book());
            let name = pretty(&id);
            let book = store.book_name(which);
            let question = move || {
                if which == Which::Local {
                    t!("books.removeConfirm", name = name)
                } else {
                    t!("books.removeFromConfirm", name = name, book = book)
                }
            };
            confirm(store, question, || t!("peer.remove"), move || {
                store.edit_book(vec![BookOp::Remove(id.clone())]);
                store.browse.ask.set(None);
            })
        }))
        .child(asked(store, |a| matches!(a, Ask::Add(_)), || t!("peer.addToBook").to_string(), move |ask| {
            let Ask::Add(id) = ask else { return view() };
            add_form(store, id)
        }))
        .child(asked(store, |a| matches!(a, Ask::EditTags(_)), || t!("peer.editTags").to_string(), move |ask| {
            let Ask::EditTags(id) = ask else { return view() };
            tags_form(store, id)
        }))
        .child(asked(store, |a| matches!(a, Ask::NewTag), || t!("tags.add").to_string(), move |_| {
            tag_form(store, None)
        }))
        .child(asked(store, |a| matches!(a, Ask::RenameTag(_)), || t!("tags.rename").to_string(), move |ask| {
            let Ask::RenameTag(old) = ask else { return view() };
            tag_form(store, Some(old))
        }))
        .child(asked(store, |a| matches!(a, Ask::RemoveTag(_)), || t!("tags.delete").to_string(), move |ask| {
            let Ask::RemoveTag(tag) = ask else { return view() };
            let (_, book, _) = untracked(|| store.shown_book());
            let count = book.entries.iter().filter(|e| e.tags.contains(&tag)).count();
            let named = tag.clone();
            let question = move || match count {
                0 => t!("tags.deleteConfirm", tag = named.as_str()),
                1 => t!("tags.deleteConfirmOne", tag = named.as_str()),
                n => t!("tags.deleteConfirmMany", tag = named.as_str(), count = n),
            };
            confirm(store, question, || t!("peer.delete"), move || {
                if store.edit_book(vec![BookOp::RemoveTag(tag.clone())]) {
                    store.browse.picked.update(|p| p.retain(|t| *t != tag));
                }
                store.browse.ask.set(None);
            })
        }))
        .child(asked(store, |a| matches!(a, Ask::TagColor(_)), || t!("tags.changeColor").to_string(), move |ask| {
            let Ask::TagColor(tag) = ask else { return view() };
            color_form(store, tag)
        }))
}

/// A question about removing something, answered by `yes`.
/// The two texts are read again when the language changes.
fn confirm(
    store: Store,
    question: impl Fn() -> String + 'static,
    yes: impl Fn() -> String + 'static,
    run: impl Fn() + 'static,
) -> View {
    view()
        .gap_3()
        .child(text(question))
        .child(actions(cancel(store), ui::button(Look::Danger, yes, run).test_id("confirm")))
}

fn rename_form(store: Store, id: String) -> View {
    let name = signal(browse::alias_of(store, &id));
    let words = pretty(&id);
    let id = stored(id);
    let save = move || {
        browse::rename(store, &id.get(), name.get_untracked().trim().to_string());
        store.browse.ask.set(None);
    };
    view()
        .gap_3()
        .child(text(move || t!("id.nameFor", id = words)))
        .child(
            ui::text_box(name)
                .label(|| t!("peer.name"))
                .placeholder(|| t!("peer.name"))
                .auto_focus(true)
                .test_id("rename")
                .on_submit(move |_: &str| save()),
        )
        .child(actions(cancel(store), ui::button(Look::Primary, || t!("common.save"), save)))
}

/// The tags to pick from, each on or off in `picked`.
fn tag_choices(store: Store, picked: Signal<Vec<String>>) -> View {
    let tags = computed(move || store.shown_book().1.tags);
    view().flex_row().flex_wrap().gap(px(6.0)).child(each(
        move || tags.get(),
        |tag: &String| tag.clone(),
        move |tag: ReadSignal<String>, _| {
            let tag = stored(tag.get_untracked());
            ui::chip(
                move || tag.get().into(),
                move || {
                    let (_, book, _) = store.shown_book();
                    ui::tag_color(&tag.get(), &book.tags, &book.colors)
                },
                move || picked.with(|p| p.contains(&tag.get())),
                move || {
                    let tag = tag.get();
                    picked.update(|p| match p.iter().position(|t| *t == tag) {
                        Some(i) => {
                            p.remove(i);
                        }
                        None => p.push(tag),
                    });
                },
            )
        },
    ))
}

/// Making a tag and ticking it, beside the choices.
fn new_tag_row(store: Store, picked: Signal<Vec<String>>) -> View {
    let name = signal(String::new());
    let add = move || {
        let tag = name.get_untracked().trim().to_string();
        if !tag.is_empty() && store.edit_book(vec![BookOp::AddTag(tag.clone())]) {
            picked.update(|p| {
                if !p.contains(&tag) {
                    p.push(tag);
                }
            });
            name.set(String::new());
        }
    };
    view()
        .flex_row()
        .gap_2()
        .child(
            ui::text_box(name)
                .label(|| t!("tags.name"))
                .placeholder(|| t!("tags.name"))
                .test_id("new-tag")
                .flex_1()
                .min_w(px(0.0))
                .on_submit(move |_: &str| add()),
        )
        .child(ui::button(Look::Soft, || t!("tags.add"), add))
}

fn add_form(store: Store, known: Option<String>) -> View {
    let (which, _, _) = untracked(|| store.shown_book());
    let typed = signal(known.clone().unwrap_or_default());
    let alias = signal(known.as_deref().map(|id| browse::known(store, id).alias).unwrap_or_default());
    let secret = signal(String::new());
    let picked = signal(store.browse.picked.get_untracked());
    let add = move || {
        let Some(id) = browse::book_id(&typed.get_untracked()) else {
            store.toasts.say(t!("id.enterIdOrIp"));
            return;
        };
        let (which, book, _) = untracked(|| store.shown_book());
        let entry = browse::book_entry(
            &book,
            which,
            &id,
            alias.get_untracked().trim(),
            &secret.get_untracked(),
            &picked.get_untracked(),
        );
        if !store.edit_book(vec![BookOp::Upsert(entry)]) {
            return;
        }
        store.browse.ask.set(None);
        store.browse.tab.set(Tab::AddressBook);
        let name = pretty(&id);
        store.toasts.say(if which == Which::Local {
            t!("books.added", name = name).to_string()
        } else {
            t!("books.addedTo", name = name, book = store.book_name(which)).to_string()
        });
    };
    let mut form = view()
        .gap_3()
        .child(
            ui::text_box(typed)
                .label(|| t!("id.idOrIp"))
                .placeholder(|| t!("id.idOrIp"))
                .auto_focus(known.is_none())
                .test_id("book-id")
                .on_submit(move |_: &str| add()),
        )
        .child(
            ui::text_box(alias)
                .label(|| t!("id.nameOptional"))
                .placeholder(|| t!("id.nameOptional"))
                .auto_focus(known.is_some())
                .test_id("book-name")
                .on_submit(move |_: &str| add()),
        );
    // This computer's book keeps no passwords.
    if which != Which::Local {
        form = form.child(
            ui::text_box(secret)
                .label(|| t!("id.passwordOptional"))
                .placeholder(|| t!("id.passwordOptional"))
                .masked(true)
                .test_id("book-secret")
                .on_submit(move |_: &str| add()),
        );
    }
    form.child(tag_choices(store, picked))
        .child(new_tag_row(store, picked))
        .child(actions(cancel(store), ui::button(Look::Primary, || t!("common.ok"), add).test_id("book-ok")))
}

fn tags_form(store: Store, id: String) -> View {
    let (_, book, _) = untracked(|| store.shown_book());
    let picked = signal(book.entry(&id).map(|e| e.tags.clone()).unwrap_or_default());
    let name = pretty(&id);
    let id = stored(id);
    let save = move || {
        let (_, book, _) = untracked(|| store.shown_book());
        if let Some(mut entry) = book.entry(&id.get()).cloned() {
            // Kept in the book's order.
            let chosen = picked.get_untracked();
            entry.tags = book.tags.iter().filter(|t| chosen.contains(t)).cloned().collect();
            store.edit_book(vec![BookOp::Upsert(entry)]);
        }
        store.browse.ask.set(None);
    };
    view()
        .gap_3()
        .child(text(move || t!("tags.of", name = name)))
        .child(tag_choices(store, picked))
        .child(new_tag_row(store, picked))
        .child(actions(cancel(store), ui::button(Look::Primary, || t!("common.save"), save)))
}

/// A new tag's name, or the new name of `old`.
fn tag_form(store: Store, old: Option<String>) -> View {
    let name = signal(old.clone().unwrap_or_default());
    let old = stored(old);
    let save = move || {
        let next = name.get_untracked().trim().to_string();
        if next.is_empty() {
            return;
        }
        let done = match old.get() {
            None => store.edit_book(vec![BookOp::AddTag(next)]),
            Some(old) => {
                let done = store.edit_book(vec![BookOp::RenameTag { from: old.clone(), to: next.clone() }]);
                if done {
                    store.browse.picked.update(|p| {
                        for t in p.iter_mut().filter(|t| **t == old) {
                            *t = next.clone();
                        }
                    });
                }
                done
            }
        };
        if done {
            store.browse.ask.set(None);
        }
    };
    view()
        .gap_3()
        .child(
            ui::text_box(name)
                .label(|| t!("tags.name"))
                .placeholder(|| t!("tags.name"))
                .auto_focus(true)
                .test_id("tag-name")
                .on_submit(move |_: &str| save()),
        )
        .child(actions(cancel(store), ui::button(Look::Primary, || t!("common.save"), save)))
}

/// The keys of the offered colors, in [`TAG_COLORS`]'s order.
const COLOR_NAMES: [&str; 12] = [
    "tags.color.red",
    "tags.color.pink",
    "tags.color.purple",
    "tags.color.indigo",
    "tags.color.blue",
    "tags.color.cyan",
    "tags.color.teal",
    "tags.color.green",
    "tags.color.lime",
    "tags.color.amber",
    "tags.color.orange",
    "tags.color.brown",
];

fn color_form(store: Store, tag: String) -> View {
    let (_, book, _) = untracked(|| store.shown_book());
    let now = book.color(&tag);
    let tag = stored(tag);
    let choose = move |color: Option<u32>| {
        store.edit_book(vec![BookOp::SetTagColor { tag: tag.get(), color }]);
        store.browse.ask.set(None);
    };
    let option = move |name: &'static str, color: Option<u32>| {
        let button = ui::color_option(
            move || t!(name).into(),
            ui::chosen_color(color),
            now == color,
            move || choose(color),
        );
        // Two to a row.
        view().w(px(180.0)).child(button)
    };
    let offered = COLOR_NAMES.into_iter().zip(TAG_COLORS).map(|(name, (_, color))| (name, Some(color)));
    let options: Vec<View> =
        std::iter::once(("tags.defaultColor", None)).chain(offered).map(|(name, color)| option(name, color)).collect();
    view()
        .gap_3()
        .child(view().flex_row().flex_wrap().gap(px(6.0)).children(options))
        .child(view().flex_row().justify_end().mt(px(8.0)).child(cancel(store)))
}
