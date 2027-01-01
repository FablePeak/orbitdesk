// burst x y clicks gap: that many clicks of the left button at one place, counted as macOS counts them, `gap` milliseconds apart.
#include <ApplicationServices/ApplicationServices.h>
#include <unistd.h>
#include <stdio.h>
int main(int argc, char **argv) {
  CGPoint p = CGPointMake(atof(argv[1]), atof(argv[2]));
  int n = atoi(argv[3]), gap = atoi(argv[4]);
  CGEventRef m = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, p, kCGMouseButtonLeft);
  CGEventPost(kCGHIDEventTap, m);
  for (int i = 1; i <= n; i++) {
    for (int up = 0; up < 2; up++) {
      CGEventRef e = CGEventCreateMouseEvent(NULL, up ? kCGEventLeftMouseUp : kCGEventLeftMouseDown, p, kCGMouseButtonLeft);
      CGEventSetIntegerValueField(e, kCGMouseEventClickState, i);
      CGEventPost(kCGHIDEventTap, e);
      if (gap) usleep(gap * 1000);
    }
  }
  usleep(100000);
  printf("posted %d\n", n);
  return 0;
}
