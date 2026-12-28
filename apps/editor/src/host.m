#import <Cocoa/Cocoa.h>
#import <QuartzCore/QuartzCore.h>

// Return the view to its offscreen GPUI parent between visits. Forward the
// host's focus changes without replacing its window or application delegate.
extern void qcode_backup(void);
typedef NS_ENUM(NSInteger, Mode) { Desktop, Entering, Editing, Leaving };
static Mode mode;
static NSView *editor;
static __weak NSResponder *previous;
static NSView *parent;
static NSURL *desktopDocument;
static BOOL desktopEdited;
static BOOL reduced;
static NSUInteger transition;

// GPUI normally installs its own application delegate. Give its menu actions
// a responder only in the mounted view's chain so sheets retain native editing.
static NSResponder *menuResponder;
static NSMenu *desktopMenu, *desktopWindows, *desktopServices;

void *qcode_backing_window(void) {
    return editor && editor.window == NSApp.mainWindow ? (__bridge void *)parent.window : NULL;
}

bool qcode_has_menu(void) {
    return menuResponder && editor.nextResponder == menuResponder;
}

void *qcode_menu_responder(Class responderClass) {
    if (!qcode_backing_window()) return NULL;
    if (!menuResponder) menuResponder = [responderClass new];
    if (!qcode_has_menu()) {
        desktopMenu = NSApp.mainMenu;
        desktopWindows = NSApp.windowsMenu;
        desktopServices = NSApp.servicesMenu;
        menuResponder.nextResponder = editor.nextResponder;
        editor.nextResponder = menuResponder;
    }
    return (__bridge void *)menuResponder;
}

static void restoreMenus(void) {
    if (!qcode_has_menu()) return;
    editor.nextResponder = menuResponder.nextResponder;
    menuResponder.nextResponder = nil;
    NSApp.mainMenu = desktopMenu;
    NSApp.windowsMenu = desktopWindows;
    NSApp.servicesMenu = desktopServices;
    desktopMenu = desktopWindows = desktopServices = nil;
}

static void detach(void) {
    if (!editor) return;
    ++transition;
    mode = Desktop;
    restoreMenus();
    // RSCode updates the represented file and dirty dot only when they change.
    // Park both with the view so each workbench resumes its own document.
    NSWindow *host = editor.window;
    parent.window.representedURL = host.representedURL;
    parent.window.documentEdited = host.documentEdited;
    host.representedURL = desktopDocument;
    host.documentEdited = desktopEdited;
    desktopDocument = nil;
    [host makeFirstResponder:previous ?: editor.superview];
    [editor removeFromSuperview];
    [parent addSubview:editor];
    [parent.window.delegate windowDidResignKey:[NSNotification notificationWithName:NSWindowDidResignKeyNotification object:parent.window]];
    parent = nil;
    editor = nil;
}

static void animate(BOOL entering) {
    NSView *view = editor;
    NSUInteger generation = ++transition;
    mode = entering ? Entering : Leaving;
    NSTimeInterval duration = reduced || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion ? 0 : 0.21;
    CAMediaTimingFunction *curve = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseInEaseOut];
    // Crossfade in place so the two title bars share a stationary switch.
    [NSAnimationContext runAnimationGroup:^(NSAnimationContext *context) {
        context.duration = duration;
        context.timingFunction = curve;
        view.animator.alphaValue = entering ? 1 : 0;
    } completionHandler:^{
        if (generation != transition) return;
        mode = entering ? Editing : Desktop;
        if (!entering) detach();
    }];
}

void qcode_hide(void) {
    if (mode != Editing && mode != Entering) return;
    animate(NO);
}

static bool mountView(NSWindow *host, void *raw, bool reduceMotion) {
    if (!host.contentView || !raw) return false;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
        [center addObserverForName:NSWindowDidBecomeKeyNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
            if (note.object == editor.window) [parent.window.delegate windowDidBecomeKey:note];
        }];
        [center addObserverForName:NSWindowDidResignKeyNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
            if (note.object == editor.window) [parent.window.delegate windowDidResignKey:note];
        }];
        [center addObserverForName:NSWindowDidResignMainNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
            if (note.object == editor.window) restoreMenus();
        }];
        [center addObserverForName:NSWindowWillCloseNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
            if (note.object == editor.window) {
                qcode_backup();
                detach();
            }
        }];
        [center addObserverForName:NSApplicationWillTerminateNotification object:nil queue:nil usingBlock:^(NSNotification * __unused note) {
            qcode_backup();
        }];
        [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent *(NSEvent *event) {
            if ((mode == Editing || mode == Entering) && event.window == editor.window) {
                NSEventModifierFlags flags = event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagOption | NSEventModifierFlagControl | NSEventModifierFlagShift);
                if (flags == (NSEventModifierFlagCommand | NSEventModifierFlagOption) && [event.charactersIgnoringModifiers isEqualToString:@"a"]) {
                    qcode_hide();
                    return nil;
                }
            }
            return event;
        }];
    });
    detach();
    previous = host.firstResponder;
    reduced = reduceMotion;
    editor = (__bridge NSView *)raw;
    parent = editor.superview;
    desktopDocument = host.representedURL;
    desktopEdited = host.documentEdited;
    host.representedURL = parent.window.representedURL;
    host.documentEdited = parent.window.documentEdited;
    editor.frame = host.contentView.bounds;
    editor.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    editor.alphaValue = 0;
    [host.contentView addSubview:editor];
    [host makeFirstResponder:editor];
    if (host.isKeyWindow) [parent.window.delegate windowDidBecomeKey:[NSNotification notificationWithName:NSWindowDidBecomeKeyNotification object:parent.window]];
    [editor setNeedsDisplay:YES];
    animate(YES);
    return true;
}

bool qcode_mount(void *raw, bool reduceMotion) {
    return mountView(NSApp.keyWindow ?: NSApp.mainWindow, raw, reduceMotion);
}

bool qcode_switch(void *raw) {
    if (mode != Editing && mode != Entering) return false;
    if (editor == (__bridge NSView *)raw) return true;
    return mountView(editor.window, raw, reduced);
}
