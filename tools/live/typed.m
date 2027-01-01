// A window of this check's own with a text box: what is typed there goes into a file.
#import <Cocoa/Cocoa.h>

@interface NSTextView (Named)
- (void)insertTitle:(NSMenuItem *)item;
@end
@implementation NSTextView (Named)
- (void)insertTitle:(NSMenuItem *)item { [self insertText:item.title replacementRange:NSMakeRange(NSNotFound, 0)]; }
@end

int main(int argc, const char **argv) {
    @autoreleasepool {
        NSString *path = [NSString stringWithUTF8String:argv[1]];
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSWindow *w = [[NSWindow alloc] initWithContentRect:NSMakeRect(560, 90, 420, 220) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        w.title = @"Typed here";
        NSTextView *t = [[NSTextView alloc] initWithFrame:w.contentView.bounds];
        t.automaticTextReplacementEnabled = t.automaticSpellingCorrectionEnabled = t.automaticQuoteSubstitutionEnabled = t.automaticDashSubstitutionEnabled = NO;
        w.contentView = t;
        // The Edit menu every program has: Command's shortcuts go through it.
        NSMenu *bar = [NSMenu new], *edit = [[NSMenu alloc] initWithTitle:@"Edit"];
        [edit addItemWithTitle:@"Undo" action:@selector(undo:) keyEquivalent:@"z"];
        [edit addItemWithTitle:@"Cut" action:@selector(cut:) keyEquivalent:@"x"];
        [edit addItemWithTitle:@"Copy" action:@selector(copy:) keyEquivalent:@"c"];
        [edit addItemWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
        [edit addItemWithTitle:@"Select All" action:@selector(selectAll:) keyEquivalent:@"a"];
        // Shortcuts with a sign or a digit: each leaves its name in the text.
        for (NSArray *k in @[@[@"[slash]", @"/"], @[@"[plus]", @"+"], @[@"[one]", @"1"]]) {
            NSMenuItem *i = [edit addItemWithTitle:k[0] action:@selector(insertTitle:) keyEquivalent:k[1]];
            i.target = t;
        }
        [bar addItem:[NSMenuItem new]];
        NSMenuItem *e = [NSMenuItem new];
        e.submenu = edit;
        [bar addItem:e];
        app.mainMenu = bar;
        [w makeKeyAndOrderFront:nil];
        [w makeFirstResponder:t];
        [app activateIgnoringOtherApps:YES];
        [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:YES block:^(NSTimer *_) {
            [t.string writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:nil];
        }];
        [app run];
    }
    return 0;
}
