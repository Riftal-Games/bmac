// Loaded into the app under test by e2e/wdio.conf.ts. Hands key presses to the app's own window, from inside its own
// process, so none can reach another app and the window may stay in the background. Also tells whether the app was ever
// the active one.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <sys/socket.h>
#import <sys/un.h>

static BOOL wasActive = NO;

static NSString *answerTo(NSString *request) {
  if ([request isEqualToString:@"was active"]) return wasActive ? @"yes" : @"no";
  NSArray<NSString *> *parts = [request componentsSeparatedByString:@" "];
  if (parts.count != 3) return @"a request is <key code> <modifier flags> <character code>";
  unsigned short keyCode = (unsigned short)parts[0].intValue;
  NSEventModifierFlags flags = (NSEventModifierFlags)parts[1].longLongValue;
  unichar character = (unichar)parts[2].intValue;

  NSMutableArray<NSWindow *> *windows = [NSMutableArray array];
  for (NSWindow *window in NSApp.windows) {
    if (window.visible && window.canBecomeKeyWindow) [windows addObject:window];
  }
  if (windows.count != 1) return [NSString stringWithFormat:@"%lu windows are open, not 1", windows.count];
  NSWindow *window = windows[0];
  if (![window.firstResponder isKindOfClass:WKWebView.class]) {
    return [NSString stringWithFormat:@"the window's keys go to %@, not the page", window.firstResponder.className];
  }

  NSString *characters = [NSString stringWithCharacters:&character length:1];
  for (NSNumber *type in @[ @(NSEventTypeKeyDown), @(NSEventTypeKeyUp) ]) {
    [window sendEvent:[NSEvent keyEventWithType:type.unsignedIntegerValue
                                       location:NSZeroPoint
                                  modifierFlags:flags
                                      timestamp:NSProcessInfo.processInfo.systemUptime
                                   windowNumber:window.windowNumber
                                        context:nil
                                     characters:characters
                    charactersIgnoringModifiers:characters
                                      isARepeat:NO
                                        keyCode:keyCode]];
  }
  return @"ok";
}

static void serve(int listener) {
  for (;;) {
    int client = accept(listener, NULL, NULL);
    if (client < 0) continue;
    char buffer[128];
    ssize_t length = read(client, buffer, sizeof buffer);
    if (length > 0) {
      @autoreleasepool {
        NSString *request = [[NSString alloc] initWithBytes:buffer length:length encoding:NSUTF8StringEncoding];
        __block NSString *answer;
        dispatch_sync(dispatch_get_main_queue(), ^{
          answer = answerTo(request);
        });
        const char *text = answer.UTF8String;
        write(client, text, strlen(text));
      }
    }
    close(client);
  }
}

__attribute__((constructor)) static void start(void) {
  // Programs the app starts, such as the stand-in game, must not load this too.
  unsetenv("DYLD_INSERT_LIBRARIES");
  const char *path = getenv("BMAC_E2E_KEYS_SOCKET");
  struct sockaddr_un address = {.sun_family = AF_UNIX};
  if (!path || strlen(path) >= sizeof address.sun_path) return;
  strcpy(address.sun_path, path);
  unsetenv("BMAC_E2E_KEYS_SOCKET");
  // A relaunched app finds the socket of the one before it.
  unlink(address.sun_path);
  int listener = socket(AF_UNIX, SOCK_STREAM, 0);
  if (listener < 0 || bind(listener, (struct sockaddr *)&address, sizeof address) != 0 || listen(listener, 4) != 0) {
    perror("e2e keys");
    return;
  }
  [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification
                                                  object:nil
                                                   queue:nil
                                              usingBlock:^(NSNotification *note) {
                                                (void)note;
                                                wasActive = YES;
                                              }];
  dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
    serve(listener);
  });
}
