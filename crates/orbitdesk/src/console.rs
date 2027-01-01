//! A release build on Windows is a window program: it is started without a
//! console, so a command typed in a terminal had nowhere to print to and no
//! Ctrl+C to hear. It borrows the terminal's console.

/// Said by a host that starts itself again, which is not to take the terminal
/// the first one was typed in.
#[cfg(any(windows, test))]
pub const RELAUNCHED: &str = "--relaunched";

/// Whether these arguments are a command someone types, not the app and not
/// what Orbitdesk itself starts.
#[cfg(any(windows, test))]
fn typed(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        None | Some("--tray" | "undo-watch") => false,
        Some("host") => !args.iter().any(|a| a == "--service" || a == RELAUNCHED),
        Some(_) => true,
    }
}

/// What was borrowed.
#[derive(Default)]
pub struct Borrowed {
    /// The terminal's console is ours too, and its shell may not be waiting
    /// for us: what is typed there then goes to the shell.
    pub console: bool,
    /// Standard input is a file or a pipe someone gave.
    pub input_given: bool,
}

/// Puts a typed command on the console of the program that started it: what it
/// wasn't given to write to is that console, and Ctrl+C there reaches it. What
/// was given, a file or a pipe, is kept. To be called before anything is
/// printed or logged.
#[cfg(windows)]
pub fn borrow(args: &[String]) -> Borrowed {
    use windows::Win32::Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, FILE_TYPE_UNKNOWN, GetFileType};
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};

    if !typed(args) {
        return Borrowed::default();
    }
    let all = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    let given = all.map(|which| unsafe { GetStdHandle(which).ok().filter(|h| !h.is_invalid() && GetFileType(*h) != FILE_TYPE_UNKNOWN) });
    // Also with somewhere to write (`host | more`): only what is on a console
    // hears its Ctrl+C. Fails where the parent has none, and nothing changes.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_err() {
        return Borrowed::default();
    }
    // `println!` panics when nobody reads any more (PowerShell's `> file` does
    // not wait, and closes it). Without a console that was said to nobody, and
    // it isn't to appear in the terminal now.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if !panic.payload().downcast_ref::<String>().is_some_and(|said| said.starts_with("failed printing to stdout")) {
            hook(panic);
        }
    }));
    // Attaching puts the console's own handles in the place of all three, of
    // those given too unless the parent named them (STARTF_USESTDHANDLES),
    // which cmd does not: they go back.
    for (which, given) in all.into_iter().zip(given) {
        if let Some(handle) = given {
            let _ = unsafe { SetStdHandle(which, handle) };
        }
    }
    Borrowed { console: true, input_given: given[0].is_some_and(|h| matches!(unsafe { GetFileType(h) }, FILE_TYPE_DISK | FILE_TYPE_PIPE)) }
}

/// Elsewhere a program has the terminal it was started in.
#[cfg(not(windows))]
pub fn borrow(_: &[String]) -> Borrowed {
    Borrowed::default()
}

/// Whether the log may colour its lines: only on a terminal that takes the
/// codes, which a file and a pipe don't.
#[cfg(windows)]
pub fn colours() -> bool {
    use windows::Win32::System::Console::{CONSOLE_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleMode};

    // Both fail for what is no console; the old one takes them once asked.
    unsafe {
        GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|out| {
            let mut mode = CONSOLE_MODE::default();
            GetConsoleMode(out, &mut mode).is_ok() && SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING).is_ok()
        })
    }
}

#[cfg(not(windows))]
pub fn colours() -> bool {
    std::io::IsTerminal::is_terminal(&std::io::stdout())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_typed_commands_take_a_terminal() {
        let typed = |line: &str| typed(&line.split_whitespace().map(String::from).collect::<Vec<_>>());
        for command in ["help", "host", "whoami", "--get-id", "get-id", "service install --system", "login alice", "no-such-command"] {
            assert!(typed(command), "{command}");
        }
        // The app, and what it, its service and its updater start.
        for ours in ["", "--tray", "undo-watch 12", "host --service", "host --relaunched"] {
            assert!(!typed(ours), "{ours:?}");
        }
    }
}
