// A second display on a Mac without one: macOS' own virtual display, by its undocumented classes.
// virtual_display <width> <height> [dense]: plugs it, prints every display; a line "x y" on stdin moves it; end of input takes it away.
#import <Cocoa/Cocoa.h>
@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(unsigned)w height:(unsigned)h refreshRate:(double)r;
@end
@interface CGVirtualDisplaySettings : NSObject
@property(retain) NSArray *modes;
@property unsigned hiDPI;
@end
@interface CGVirtualDisplayDescriptor : NSObject
@property(retain) dispatch_queue_t queue;
@property(retain) NSString *name;
@property unsigned maxPixelsWide, maxPixelsHigh, productID, vendorID, serialNum;
@property CGSize sizeInMillimeters;
@end
@interface CGVirtualDisplay : NSObject
@property(readonly) unsigned displayID;
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)d;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)s;
@end
static void list(void) {
  CGDirectDisplayID d[8]; uint32_t n = 0;
  CGGetActiveDisplayList(8, d, &n);
  printf("displays:");
  for (uint32_t i = 0; i < n; i++) { CGRect r = CGDisplayBounds(d[i]); printf(" %.0f,%.0f,%.0f,%.0f", r.origin.x, r.origin.y, r.size.width, r.size.height); }
  printf("\n"); fflush(stdout);
}
// The mode of that size with twice the pixels, which only shows among the doubles.
static int dense(CGDirectDisplayID disp, size_t w, size_t h) {
  NSArray *all = CFBridgingRelease(CGDisplayCopyAllDisplayModes(disp, (__bridge CFDictionaryRef)@{(__bridge NSString *)kCGDisplayShowDuplicateLowResolutionModes: @YES}));
  for (id o in all) {
    CGDisplayModeRef m = (__bridge CGDisplayModeRef)o;
    printf("mode %zux%zu of %zux%zu pixels\n", CGDisplayModeGetWidth(m), CGDisplayModeGetHeight(m), CGDisplayModeGetPixelWidth(m), CGDisplayModeGetPixelHeight(m));
    if (CGDisplayModeGetWidth(m) == w && CGDisplayModeGetHeight(m) == h && CGDisplayModeGetPixelWidth(m) == 2 * w) return CGDisplaySetDisplayMode(disp, m, NULL);
  }
  return -1;
}
int main(int argc, char **argv) { @autoreleasepool {
  unsigned w = atoi(argv[1]), h = atoi(argv[2]), k = argc > 3 ? 2 : 1;
  CGVirtualDisplayDescriptor *d = [NSClassFromString(@"CGVirtualDisplayDescriptor") new];
  d.queue = dispatch_get_main_queue(); d.name = @"Live check"; d.maxPixelsWide = w * k; d.maxPixelsHigh = h * k; d.sizeInMillimeters = CGSizeMake(500, 300); d.productID = 1; d.vendorID = 1; d.serialNum = 1;
  CGVirtualDisplay *v = [[NSClassFromString(@"CGVirtualDisplay") alloc] initWithDescriptor:d];
  CGVirtualDisplaySettings *s = [NSClassFromString(@"CGVirtualDisplaySettings") new];
  Class M = NSClassFromString(@"CGVirtualDisplayMode");
  s.hiDPI = k - 1; s.modes = k == 1 ? @[[[M alloc] initWithWidth:w height:h refreshRate:60]] : @[[[M alloc] initWithWidth:w * 2 height:h * 2 refreshRate:60], [[M alloc] initWithWidth:w height:h refreshRate:60]];
  printf("plugged: %d, id %u\n", v ? [v applySettings:s] : -1, v.displayID); fflush(stdout);
  [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:2]];
  if (k == 2) { printf("dense: %d\n", dense(v.displayID, w, h)); [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:2]]; }
  list();
  char line[100]; int x, y;
  while (fgets(line, sizeof line, stdin)) {
    if (sscanf(line, "%d %d", &x, &y) == 2) {
      CGDisplayConfigRef c; CGDirectDisplayID was = CGMainDisplayID(); CGBeginDisplayConfiguration(&c); CGConfigureDisplayOrigin(c, v.displayID, x, y);
      if (!x && !y && was != v.displayID) CGConfigureDisplayOrigin(c, was, (int)CGDisplayBounds(v.displayID).size.width, 0);  // the one at 0,0 is the main one
      if ((x || y) && was == v.displayID) {  // macOS remembers this one as the main one: then the other is that now
        CGDirectDisplayID all[8]; uint32_t n = 0; CGGetActiveDisplayList(8, all, &n);
        for (uint32_t i = 0; i < n; i++) if (all[i] != v.displayID) CGConfigureDisplayOrigin(c, all[i], 0, 0);
      }
      printf("moved: %d\n", CGCompleteDisplayConfiguration(c, kCGConfigureForSession));
      [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:1.5]];
      list();
    }
  }
  (void)v.displayID;
} return 0; }
