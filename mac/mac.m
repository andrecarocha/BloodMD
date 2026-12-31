// See package.blood. Everything here runs on the main thread. Events queue up and a byte on a pipe
// wakes the app, which declares the pipe's read end through `Shell.fd`.
#import <AppKit/AppKit.h>
#import <CoreText/CoreText.h>
#import <dlfcn.h>
#import <fcntl.h>
#import <objc/runtime.h>
#import <unistd.h>

// Defined by the `ui` package's macOS host.
extern void *blood_mac_nswindow(uint64_t host);

enum { EV_COMMAND = 1, EV_OPEN = 2, EV_APPEARANCE = 3, EV_ALERT = 4, EV_REOPEN = 5 };

@interface BmdEvent : NSObject {
@public
    uint32_t kind;
    uint64_t a, b;
    NSData *text;
}
@end
@implementation BmdEvent
@end

static NSMutableArray<BmdEvent *> *g_events;
static int g_pipe[2] = { -1, -1 };

static void push_event(uint32_t kind, uint64_t a, uint64_t b, NSData *text) {
    BmdEvent *e = [BmdEvent new];
    e->kind = kind;
    e->a = a;
    e->b = b;
    e->text = text ? text : [NSData data];
    [g_events addObject:e];
    // A full pipe already has a wake pending.
    (void)!write(g_pipe[1], "!", 1);
    // With no window open ui waits for AppKit events instead of the pipe, and an Apple event, such as
    // a file opened from Finder, isn't one.
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0
                                       timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0]
             atStart:NO];
}

// What a menu item does in a window that isn't a document's, such as an open or save panel: the
// editing shortcuts work in its own text, and the rest do nothing.
static SEL panel_action(NSMenuItem *item) {
    NSString *key = item.keyEquivalent;
    bool shift = item.keyEquivalentModifierMask & NSEventModifierFlagShift;
    if ([key isEqualToString:@"z"]) return shift ? @selector(redo:) : @selector(undo:);
    if (shift) return NULL;
    return [key isEqualToString:@"x"] ? @selector(cut:)
        : [key isEqualToString:@"c"]  ? @selector(copy:)
        : [key isEqualToString:@"v"]  ? @selector(paste:)
        : [key isEqualToString:@"a"]  ? @selector(selectAll:)
                                      : NULL;
}

// The key window if it is neither a document's nor a sheet: the About panel.
static NSWindow *other_window(void) {
    NSWindow *win = NSApp.keyWindow;
    return win && !win.sheetParent && ![win.firstResponder isKindOfClass:objc_getClass("UiMetalView")] ? win : nil;
}

static bool closes(NSMenuItem *item) { return [item.keyEquivalent isEqualToString:@"w"]; }

// Whether a document window is open and not minimized.
static bool window_on_screen(void) {
    for (NSWindow *win in NSApp.windows) {
        if (win.visible && !win.miniaturized && [win.firstResponder isKindOfClass:objc_getClass("UiMetalView")]) return true;
    }
    return false;
}

@interface BmdTarget : NSObject <NSMenuItemValidation>
@end
@implementation BmdTarget {
@public
    NSSet<NSNumber *> *disabled;
    NSSet<NSNumber *> *needWindow;
}
- (void)command:(NSMenuItem *)item {
    if (NSApp.modalWindow) {
        SEL action = panel_action(item);
        if (action) [NSApp sendAction:action to:nil from:item];
        return;
    }
    NSWindow *other = [needWindow containsObject:@(item.tag)] ? other_window() : nil;
    if (other) {
        if (closes(item)) [other performClose:nil];
        else if (panel_action(item)) [NSApp sendAction:panel_action(item) to:nil from:item];
        return;
    }
    // Typed text reaches the app through ui's own queue, so a shortcut goes there too or it would run
    // before or after keys pressed around it. ui drops text being composed, so then the pipe has to do.
    NSView<NSTextInputClient> *view = (NSView<NSTextInputClient> *)NSApp.keyWindow.firstResponder;
    if ([view isKindOfClass:objc_getClass("UiMetalView")] && !view.hasMarkedText) {
        NSString *text = [NSString stringWithFormat:@"\uFDD0%ld", (long)item.tag];
        [view insertText:text replacementRange:NSMakeRange(NSNotFound, 0)];
        return;
    }
    push_event(EV_COMMAND, (uint64_t)item.tag, 0, nil);
}
- (BOOL)validateMenuItem:(NSMenuItem *)item {
    if (NSApp.modalWindow) return panel_action(item) != NULL;
    if ([needWindow containsObject:@(item.tag)] && other_window()) return closes(item) || panel_action(item);
    // Checked here, because a window tells the app nothing when it is minimized.
    if ([needWindow containsObject:@(item.tag)] && !window_on_screen()) return NO;
    return ![disabled containsObject:@(item.tag)];
}
- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object change:(NSDictionary *)change context:(void *)ctx {
    (void)path; (void)object; (void)change; (void)ctx;
    push_event(EV_APPEARANCE, 0, 0, nil);
}
@end

static BmdTarget *g_target;

static NSString *string_of(const uint8_t *p, size_t n) {
    NSString *s = n ? [[NSString alloc] initWithBytes:p length:n encoding:NSUTF8StringEncoding] : nil;
    return s ? s : @"";
}

static void open_urls(id self, SEL sel, NSApplication *app, NSArray<NSURL *> *urls) {
    (void)self; (void)sel; (void)app;
    for (NSURL *url in urls) {
        if (!url.isFileURL) continue;
        const char *path = url.fileSystemRepresentation;
        push_event(EV_OPEN, 0, 0, [NSData dataWithBytes:path length:strlen(path)]);
    }
}

// ui's own handler, which only tells windows that are open.
static BOOL (*g_ui_reopen)(id, SEL, NSApplication *, BOOL);

static BOOL handle_reopen(id self, SEL sel, NSApplication *app, BOOL visible) {
    if (visible) return g_ui_reopen ? g_ui_reopen(self, sel, app, visible) : YES;
    push_event(EV_REOPEN, 0, 0, nil);
    return NO;
}

// Puts the window's buttons where a 38-point title bar wants them. AppKit moves them back whenever it
// lays out its own, shorter bar.
static void place_buttons(NSWindow *win) {
    if (win.styleMask & NSWindowStyleMaskFullScreen) return;
    NSButton *close = [win standardWindowButton:NSWindowCloseButton];
    NSButton *mini = [win standardWindowButton:NSWindowMiniaturizeButton];
    NSButton *zoom = [win standardWindowButton:NSWindowZoomButton];
    if (!close || !mini || !zoom) return;
    CGFloat bar = NSHeight(win.frame) - NSHeight(win.contentLayoutRect);
    CGFloat step = NSMinX(mini.frame) - NSMinX(close.frame);
    NSPoint at = NSMakePoint(14, bar - 12 - NSHeight(close.frame));
    for (NSButton *b in @[ close, mini, zoom ]) {
        if (!NSEqualPoints(b.frame.origin, at)) [b setFrameOrigin:at];
        at.x += step;
    }
}

// Blood runs `main` with no autorelease pool, so every function here that uses AppKit makes its own.
// Without one, closed windows would never be freed.

// Call before the first window opens: files that launched the app arrive while AppKit starts.
// Returns the pipe's read end, or -1.
int32_t bloodmd_mac_start(void) {
    @autoreleasepool {
        if (g_target) return g_pipe[0];
        if (pipe(g_pipe) != 0) return -1;
        for (int i = 0; i < 2; i++) {
            fcntl(g_pipe[i], F_SETFL, O_NONBLOCK);
            fcntl(g_pipe[i], F_SETFD, FD_CLOEXEC);
        }
        for (NSNotificationName name in @[ NSWindowDidResizeNotification, NSWindowDidBecomeKeyNotification, NSWindowDidExitFullScreenNotification ]) {
            [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) {
                NSWindow *win = n.object;
                if (win.titlebarAppearsTransparent) place_buttons(win);
            }];
        }
        // The accent popup replaces the letter already typed, which ui ignores, so é would come out as eé.
        [NSUserDefaults.standardUserDefaults registerDefaults:@{ @"ApplePressAndHoldEnabled" : @NO }];
        g_events = [NSMutableArray new];
        g_target = [BmdTarget new];
        Class delegate = objc_getClass("UiAppDelegate");
        // ui 0.0.28 has no openURLs method. If a later release adds one, this reports it.
        bool ok = delegate && class_addMethod(delegate, @selector(application:openURLs:), (IMP)open_urls, "v@:@@");
        if (delegate) {
            g_ui_reopen = (BOOL (*)(id, SEL, NSApplication *, BOOL))class_replaceMethod(
                delegate, @selector(applicationShouldHandleReopen:hasVisibleWindows:), (IMP)handle_reopen, "B@:@B");
        }
        if (!ok) fprintf(stderr, "bloodmd: ui's app delegate changed, so opening files from Finder may not work\n");
        return g_pipe[0];
    }
}

// Pops one event into the out-params and returns its text length, or -1 when none is left.
int64_t bloodmd_mac_next(uint32_t *kind, uint64_t *a, uint64_t *b, uint8_t *text, size_t cap) {
    @autoreleasepool {
        char drain[64];
        while (read(g_pipe[0], drain, sizeof drain) > 0) {}
        if (g_events.count == 0) return -1;
        BmdEvent *e = g_events.firstObject;
        [g_events removeObjectAtIndex:0];
        size_t n = e->text.length < cap ? e->text.length : cap;
        if (n) memcpy(text, e->text.bytes, n);
        *kind = e->kind;
        *a = e->a;
        *b = e->b;
        // Leave a wake for the rest in case the caller stops here.
        if (g_events.count) (void)!write(g_pipe[1], "!", 1);
        return (int64_t)n;
    }
}

static SEL standard_action(NSString *name) {
    static NSDictionary<NSString *, NSString *> *map;
    if (!map) map = @{
        @"about" : @"orderFrontStandardAboutPanel:", @"hide" : @"hide:",
        @"hide-others" : @"hideOtherApplications:", @"show-all" : @"unhideAllApplications:",
        @"minimize" : @"performMiniaturize:", @"zoom" : @"performZoom:",
        @"characters" : @"orderFrontCharacterPalette:", @"full-screen" : @"toggleFullScreen:",
    };
    NSString *sel = map[name];
    return sel ? NSSelectorFromString(sel) : NULL;
}

// Replaces the menu bar. One item per line, fields split by tabs:
//   menu <title> | sub <title> | end | sep | services | <id or standard action> <title> <key> <mods>
// `mods` holds any of c (command), s (shift), o (option), t (control).
void bloodmd_mac_set_menus(const uint8_t *spec, size_t len) {
    @autoreleasepool {
        NSMenu *bar = [NSMenu new];
        NSMenu *menu = nil, *parent = nil;
        for (NSString *line in [string_of(spec, len) componentsSeparatedByString:@"\n"]) {
            NSArray<NSString *> *f = [line componentsSeparatedByString:@"\t"];
            NSString *kind = f[0];
            if (kind.length == 0) continue;
            if ([kind isEqualToString:@"menu"] || [kind isEqualToString:@"sub"]) {
                NSMenu *m = [[NSMenu alloc] initWithTitle:f[1]];
                NSMenuItem *holder = [[NSMenuItem alloc] initWithTitle:f[1] action:nil keyEquivalent:@""];
                holder.submenu = m;
                bool sub = [kind isEqualToString:@"sub"];
                parent = sub ? menu : nil;
                [(sub ? menu : bar) addItem:holder];
                menu = m;
                if (!sub && [f[1] isEqualToString:@"Window"]) [NSApp setWindowsMenu:m];
                if (!sub && [f[1] isEqualToString:@"Help"]) [NSApp setHelpMenu:m];
            } else if ([kind isEqualToString:@"end"]) {
                menu = parent;
            } else if ([kind isEqualToString:@"sep"]) {
                [menu addItem:[NSMenuItem separatorItem]];
            } else if ([kind isEqualToString:@"services"]) {
                NSMenu *m = [[NSMenu alloc] initWithTitle:@"Services"];
                [menu addItemWithTitle:@"Services" action:nil keyEquivalent:@""].submenu = m;
                [NSApp setServicesMenu:m];
            } else if (f.count == 4) {
                SEL std = standard_action(kind);
                NSMenuItem *item = [menu addItemWithTitle:f[1] action:std ? std : @selector(command:) keyEquivalent:f[2]];
                if (!std) {
                    item.target = g_target;
                    item.tag = kind.integerValue;
                }
                NSEventModifierFlags mods = 0;
                if ([f[3] containsString:@"c"]) mods |= NSEventModifierFlagCommand;
                if ([f[3] containsString:@"s"]) mods |= NSEventModifierFlagShift;
                if ([f[3] containsString:@"o"]) mods |= NSEventModifierFlagOption;
                if ([f[3] containsString:@"t"]) mods |= NSEventModifierFlagControl;
                item.keyEquivalentModifierMask = mods;
            }
        }
        [NSApp setMainMenu:bar];
        static bool observing;
        if (!observing) [NSApp addObserver:g_target forKeyPath:@"effectiveAppearance" options:0 context:NULL];
        observing = true;
    }
}

static NSSet<NSNumber *> *set_of(const uint64_t *ids, size_t n) {
    NSMutableSet *set = [NSMutableSet new];
    for (size_t i = 0; i < n; i++) [set addObject:@(ids[i])];
    return set;
}

// Greys out exactly these command ids.
void bloodmd_mac_disable(const uint64_t *ids, size_t n) {
    @autoreleasepool { g_target->disabled = set_of(ids, n); }
}

// Also greys out these while no document window is on screen.
void bloodmd_mac_need_window(const uint64_t *ids, size_t n) {
    @autoreleasepool { g_target->needWindow = set_of(ids, n); }
}

// Makes the pipe readable. Safe from any thread.
void bloodmd_mac_wake(void) { (void)!write(g_pipe[1], "!", 1); }

bool bloodmd_mac_is_dark(void) {
    @autoreleasepool {
        // Also asked before the first window exists.
        NSAppearance *look = [NSApplication sharedApplication].effectiveAppearance;
        NSAppearanceName name = [look bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]];
        return [name isEqualToString:NSAppearanceNameDarkAqua];
    }
}

void bloodmd_mac_bring_front(uint64_t host) {
    @autoreleasepool {
        NSWindow *win = (__bridge NSWindow *)blood_mac_nswindow(host);
        if (win.miniaturized) [win deminiaturize:nil];
        [win makeKeyAndOrderFront:nil];
    }
}

// Marks the window's close button and gives its title bar the file's icon and path.
void bloodmd_mac_set_document(uint64_t host, bool edited, const uint8_t *path, size_t len) {
    @autoreleasepool {
        NSWindow *win = (__bridge NSWindow *)blood_mac_nswindow(host);
        if (!win) return;
        if (win.documentEdited != edited) win.documentEdited = edited;
        place_buttons(win);
        NSString *file = len ? [NSFileManager.defaultManager stringWithFileSystemRepresentation:(const char *)path length:len] : nil;
        NSURL *url = file ? [NSURL fileURLWithPath:file isDirectory:NO] : nil;
        if (win.representedURL != url && ![win.representedURL isEqual:url]) win.representedURL = url;
    }
}

// Shows a sheet on `host`, after any it already shows, or a panel when `host` is 0. Buttons split by
// newlines, default first. The answer arrives as EV_ALERT with `a` = token and `b` = the button's
// index, or the number of buttons for a sheet that ended without an answer.
bool bloodmd_mac_alert(uint64_t host, uint64_t token, bool critical, const uint8_t *title, size_t title_len,
                       const uint8_t *detail, size_t detail_len, const uint8_t *buttons, size_t buttons_len) {
    @autoreleasepool {
        NSWindow *win = host ? (__bridge NSWindow *)blood_mac_nswindow(host) : nil;
        if (host && !win) return false;
        NSAlert *alert = [NSAlert new];
        alert.alertStyle = critical ? NSAlertStyleCritical : NSAlertStyleWarning;
        alert.messageText = string_of(title, title_len);
        alert.informativeText = string_of(detail, detail_len);
        for (NSString *b in [string_of(buttons, buttons_len) componentsSeparatedByString:@"\n"]) {
            NSButton *button = [alert addButtonWithTitle:b];
            if ([b isEqualToString:@"Don’t Save"]) {
                button.keyEquivalent = @"d";
                button.keyEquivalentModifierMask = NSEventModifierFlagCommand;
            }
        }
        void (^done)(NSModalResponse) = ^(NSModalResponse r) {
            uint64_t count = alert.buttons.count;
            uint64_t i = r >= NSAlertFirstButtonReturn ? (uint64_t)(r - NSAlertFirstButtonReturn) : count;
            push_event(EV_ALERT, token, i < count ? i : count, nil);
        };
        if (win) {
            if (win.miniaturized) [win deminiaturize:nil];
            [win makeKeyAndOrderFront:nil];
            [alert beginSheetModalForWindow:win completionHandler:done];
        } else {
            done([alert runModal]);
        }
        return true;
    }
}

// `ui` registers a font by family name or by file, and neither reaches SF Pro's italics: the names
// are private, and it takes a file's first instance, which is Ultralight. `ui` turns a path into
// fonts through this one CoreText call, so this definition, which the linker prefers over
// CoreText's, answers the made-up paths in mac.blood and passes every other URL on.
CFArrayRef CTFontManagerCreateFontDescriptorsFromURL(CFURLRef url) {
    NSString *path = ((__bridge NSURL *)url).path;
    if ([path hasPrefix:@"/bloodmd/system-"]) {
        NSFontWeight weight = [path hasSuffix:@"semibold-italic"] ? NSFontWeightSemibold
            : [path hasSuffix:@"bold-italic"]                   ? NSFontWeightBold
                                                                : NSFontWeightRegular;
        NSFont *font = [NSFont systemFontOfSize:16 weight:weight];
        NSFontDescriptor *d = [font.fontDescriptor
            fontDescriptorWithSymbolicTraits:font.fontDescriptor.symbolicTraits | NSFontDescriptorTraitItalic];
        return (CFArrayRef)CFBridgingRetain(@[ d ]);
    }
    static CFArrayRef (*real)(CFURLRef);
    if (!real) real = (CFArrayRef(*)(CFURLRef))dlsym(RTLD_NEXT, "CTFontManagerCreateFontDescriptorsFromURL");
    return real ? real(url) : NULL;
}
