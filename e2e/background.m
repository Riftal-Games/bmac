// Loaded into the app under test together with nativeKeys.m. Keeps the app in the background for a whole run, so
// that nothing typed on this Mac meanwhile can land in it, while its page behaves as in the app a player uses.
#import <AppKit/AppKit.h>
#import <objc/runtime.h>

static BOOL (*setPolicy)(NSApplication *, SEL, NSApplicationActivationPolicy);

static BOOL stayInBackground(NSApplication *app, SEL name, NSApplicationActivationPolicy wanted) {
  (void)wanted;
  return setPolicy(app, name, NSApplicationActivationPolicyProhibited);
}

static void ignoreActivation(NSApplication *app, SEL name, BOOL others) {
  (void)app, (void)name, (void)others;
}

// macOS sends the keyboard to the active app alone, whatever a window says here. WebKit does ask: in a window that
// isn't key no element matches :focus, so the specs would see no focus ring and `document.hasFocus()` would be false.
// So no spec can see a real window blur, only the one windowBlur.ts sends for the window-blur specs.
static BOOL passForKey(NSWindow *window, SEL name) {
  (void)name;
  return window.visible && window.canBecomeKeyWindow;
}

static IMP replace(Class class, SEL name, IMP with) {
  return method_setImplementation(class_getInstanceMethod(class, name), with);
}

__attribute__((constructor)) static void start(void) {
  // The programs the app starts, such as the stand-in game, never get here: nativeKeys.m, in the same library, takes
  // DYLD_INSERT_LIBRARIES out of the environment they inherit. A library of its own would have to do the same.
  // The app asks to be a regular one and to be activated as it launches, for each new web view and for each focused
  // window. The policy also covers what the app doesn't ask for, such as a click on its window.
  setPolicy = (void *)replace(NSApplication.class, @selector(setActivationPolicy:), (IMP)stayInBackground);
  replace(NSApplication.class, @selector(activateIgnoringOtherApps:), (IMP)ignoreActivation);
  replace(NSApplication.class, @selector(activate), (IMP)ignoreActivation);
  replace(NSWindow.class, @selector(isKeyWindow), (IMP)passForKey);
}
