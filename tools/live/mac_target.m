// target: a window over every display that writes down each press it is given, and where. mode <w> <h>: the main display in that size until the input ends, as the person at the Mac picks it.
#import <Cocoa/Cocoa.h>
static void told(const char *what, NSEvent *e) {
  CGPoint p = CGEventGetLocation(e.CGEvent);
  NSEventModifierFlags f = e.modifierFlags;
  BOOL press = e.type != NSEventTypeMouseMoved;
  printf("%s %ld %.0f %.0f count=%ld%s%s%s%s\n", what, press ? (long)e.buttonNumber : 0, p.x, p.y, press ? (long)e.clickCount : 0,
         f & NSEventModifierFlagCommand ? " cmd" : "", f & NSEventModifierFlagShift ? " shift" : "", f & NSEventModifierFlagControl ? " ctrl" : "", f & NSEventModifierFlagOption ? " alt" : "");
  fflush(stdout);
}
@interface V : NSView @end
@implementation V
- (BOOL)acceptsFirstMouse:(NSEvent *)e { return YES; }
- (void)mouseDown:(NSEvent *)e { told("down", e); }
- (void)mouseUp:(NSEvent *)e { told("up", e); }
- (void)mouseDragged:(NSEvent *)e { told("drag", e); }
- (void)rightMouseDown:(NSEvent *)e { told("down", e); }
- (void)rightMouseUp:(NSEvent *)e { told("up", e); }
- (void)rightMouseDragged:(NSEvent *)e { told("drag", e); }
- (void)otherMouseDown:(NSEvent *)e { told("down", e); }
- (void)otherMouseUp:(NSEvent *)e { told("up", e); }
- (void)otherMouseDragged:(NSEvent *)e { told("drag", e); }
- (void)scrollWheel:(NSEvent *)e {
  // Given to the window under the pointer, which is the one over this display; the event's own place is where it was turned.
  CGPoint p = CGEventGetLocation(e.CGEvent);
  if (e.scrollingDeltaY != 0) { printf("scroll 0 %.0f %.0f count=%ld\n", p.x, p.y, lround(e.scrollingDeltaY)); fflush(stdout); }
}
@end
@interface W : NSWindow @end
@implementation W
- (BOOL)canBecomeKeyWindow { return YES; }
@end
static NSMutableArray *all;
static void cover(void) {
  NSMutableArray *new = [NSMutableArray new];
  for (NSScreen *s in NSScreen.screens) {
    W *w = [[W alloc] initWithContentRect:s.frame styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
    w.releasedWhenClosed = NO; w.level = NSFloatingWindowLevel; w.backgroundColor = [NSColor colorWithRed:0.1 green:0.4 blue:0.3 alpha:1]; w.contentView = [V new];
    [w setFrame:s.frame display:YES]; [w orderFrontRegardless]; [new addObject:w];
  }
  for (W *w in all) [w close];
  all = new; printf("covers %lu\n", (unsigned long)new.count); fflush(stdout);
}
int main(int argc, char **argv) { @autoreleasepool {
  if (!strcmp(argv[1], "mode")) {
    size_t w = atoi(argv[2]), h = atoi(argv[3]); CGDirectDisplayID d = CGMainDisplayID();
    NSArray *m = CFBridgingRelease(CGDisplayCopyAllDisplayModes(d, NULL)); int r = -1;
    for (id o in m) { CGDisplayModeRef c = (__bridge CGDisplayModeRef)o; if (CGDisplayModeGetWidth(c) == w && CGDisplayModeGetHeight(c) == h) { r = CGDisplaySetDisplayMode(d, c, NULL); break; } }
    printf("mode %zux%zu: %d\n", w, h, r); fflush(stdout);
    getchar(); return 0;
  }
  [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyAccessory;
  [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidChangeScreenParametersNotification object:nil queue:nil usingBlock:^(NSNotification *n) { cover(); }];
  [NSTimer scheduledTimerWithTimeInterval:1 repeats:YES block:^(NSTimer *t) { for (W *w in all) [w orderFrontRegardless]; }];
  cover(); [NSApp run];
} return 0; }
