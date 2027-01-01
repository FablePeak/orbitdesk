// A window of this check's own with a text box: what is typed there goes into a file.
#import <Cocoa/Cocoa.h>

int main(int argc, const char **argv) {
    @autoreleasepool {
        NSString *path = [NSString stringWithUTF8String:argv[1]];
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSWindow *w = [[NSWindow alloc] initWithContentRect:NSMakeRect(560, 90, 420, 220) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        w.title = @"Typed here";
        NSTextView *t = [[NSTextView alloc] initWithFrame:w.contentView.bounds];
        t.automaticTextReplacementEnabled = t.automaticSpellingCorrectionEnabled = NO;
        w.contentView = t;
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
