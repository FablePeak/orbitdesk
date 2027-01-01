// The keyboard layout of this Mac: says it, or turns to another one, as a person does in the menu bar.
#import <Carbon/Carbon.h>
#import <Foundation/Foundation.h>

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc > 1) {
            NSDictionary *want = @{(__bridge id)kTISPropertyInputSourceID: [NSString stringWithUTF8String:argv[1]]};
            NSArray *all = CFBridgingRelease(TISCreateInputSourceList((__bridge CFDictionaryRef)want, true));
            if (!all.count) { puts("no such layout"); return 1; }
            TISInputSourceRef s = (__bridge TISInputSourceRef)all[0];
            OSStatus a = TISEnableInputSource(s), b = TISSelectInputSource(s);
            [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.5]];
            printf("enabled %d selected %d\n", (int)a, (int)b);
        }
        TISInputSourceRef now = TISCopyCurrentKeyboardInputSource();
        puts([(__bridge NSString *)TISGetInputSourceProperty(now, kTISPropertyInputSourceID) UTF8String]);
    }
    return 0;
}
