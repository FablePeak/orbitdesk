// Keys pressed on this Mac by this check itself, without Orbitdesk: as from its own keyboard ("0", "0+ctrl", "0+shift": key codes), or a text given to a key event ("=ế"). With "table <signs>": which keys the layout in use has for them.
#import <Carbon/Carbon.h>
#import <Cocoa/Cocoa.h>

static void post(CGEventSourceRef s, CGKeyCode k, bool down, CGEventFlags f) {
    CGEventRef e = CGEventCreateKeyboardEvent(s, k, down);
    CGEventSetFlags(e, f);
    CGEventPost(kCGHIDEventTap, e);
    CFRelease(e);
    usleep(30000);
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc > 2 && !strcmp(argv[1], "table")) {
            NSData *d = (__bridge NSData *)TISGetInputSourceProperty(TISCopyCurrentKeyboardLayoutInputSource(), kTISPropertyUnicodeKeyLayoutData);
            NSString *signs = [NSString stringWithUTF8String:argv[2]];
            for (NSUInteger i = 0; i < signs.length; i++) {
                printf("%s:", [[signs substringWithRange:NSMakeRange(i, 1)] UTF8String]);
                for (int k = 0; k < 128; k++) for (int shift = 0; shift < 2; shift++) {
                    UInt32 dead = 0; UniCharCount n = 0; UniChar out[4];
                    if (!UCKeyTranslate(d.bytes, k, kUCKeyActionDisplay, shift ? 2 : 0, LMGetKbdType(), 0, &dead, 4, &n, out) && n == 1 && out[0] == [signs characterAtIndex:i]) printf(" %d%s", k, shift ? "+shift" : "");
                }
                puts("");
            }
            return 0;
        }
        // "-private": a source of its own, as Orbitdesk has one.
        bool own = argc > 1 && !strcmp(argv[1], "-private");
        CGEventSourceRef s = CGEventSourceCreate(own ? kCGEventSourceStatePrivate : kCGEventSourceStateHIDSystemState);
        for (int i = own ? 2 : 1; i < argc; i++) {
            NSString *a = [NSString stringWithUTF8String:argv[i]];
            if ([a hasPrefix:@"~"]) { usleep([[a substringFromIndex:1] intValue] * 1000); continue; }
            // "=ế": the key going down only, as enigo sends a text; "^ế": and up again.
            // "%49=ế": the letters on another key than 0, down and up.
            bool up = [a hasPrefix:@"^"] || [a hasPrefix:@"%"];
            CGKeyCode on = 0;
            if ([a hasPrefix:@"%"]) {
                on = [[a substringFromIndex:1] intValue];
                a = [a substringFromIndex:[a rangeOfString:@"="].location];
            }
            if (up || [a hasPrefix:@"="]) {
                NSString *t = [a substringFromIndex:1];
                UniChar u[20];
                NSUInteger n = MIN(t.length, 20);
                [t getCharacters:u range:NSMakeRange(0, n)];
                CGEventRef e = CGEventCreateKeyboardEvent(s, on, true);
                CGEventKeyboardSetUnicodeString(e, n, u);
                CGEventSetFlags(e, 0);
                CGEventPost(kCGHIDEventTap, e);
                CFRelease(e);
                if (up) post(s, on, false, 0);
                usleep(60000);
                continue;
            }
            NSArray *p = [a componentsSeparatedByString:@"+"];
            CGKeyCode k = [p[0] intValue];
            CGEventFlags f = 0;
            NSArray *names = @[@"ctrl", @"shift", @"cmd"];
            CGKeyCode codes[] = {kVK_Control, kVK_Shift, kVK_Command};
            CGEventFlags flags[] = {kCGEventFlagMaskControl, kCGEventFlagMaskShift, kCGEventFlagMaskCommand};
            for (int j = 0; j < 3; j++) if ([p containsObject:names[j]]) post(s, codes[j], true, f |= flags[j]);
            post(s, k, true, f);
            post(s, k, false, f);
            for (int j = 2; j >= 0; j--) if ([p containsObject:names[j]]) post(s, codes[j], false, f &= ~flags[j]);
            usleep(60000);
        }
    }
    return 0;
}
