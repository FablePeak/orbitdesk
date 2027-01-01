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
int main(int argc, char **argv) { @autoreleasepool {
  unsigned w = atoi(argv[1]), h = atoi(argv[2]), k = argc > 3 ? 2 : 1;
  CGVirtualDisplayDescriptor *d = [NSClassFromString(@"CGVirtualDisplayDescriptor") new];
  d.queue = dispatch_get_main_queue(); d.name = @"Live check"; d.maxPixelsWide = w * k; d.maxPixelsHigh = h * k; d.sizeInMillimeters = CGSizeMake(500, 300); d.productID = 1; d.vendorID = 1; d.serialNum = 1;
  CGVirtualDisplay *v = [[NSClassFromString(@"CGVirtualDisplay") alloc] initWithDescriptor:d];
  CGVirtualDisplaySettings *s = [NSClassFromString(@"CGVirtualDisplaySettings") new];
  s.hiDPI = k - 1; s.modes = @[[[NSClassFromString(@"CGVirtualDisplayMode") alloc] initWithWidth:w height:h refreshRate:60]];
  printf("plugged: %d, id %u\n", v ? [v applySettings:s] : -1, v.displayID); fflush(stdout);
  [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:2]];
  list();
  char line[100]; int x, y;
  while (fgets(line, sizeof line, stdin)) {
    if (sscanf(line, "%d %d", &x, &y) == 2) {
      CGDisplayConfigRef c; CGBeginDisplayConfiguration(&c); CGConfigureDisplayOrigin(c, v.displayID, x, y); printf("moved: %d\n", CGCompleteDisplayConfiguration(c, kCGConfigureForSession));
      [[NSRunLoop currentRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:1.5]];
      list();
    }
  }
  (void)v.displayID;
} return 0; }
