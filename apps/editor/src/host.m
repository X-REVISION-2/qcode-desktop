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
static BOOL reduced;
static NSUInteger transition;

static void detach(void) {
    if (!editor) return;
    ++transition;
    mode = Desktop;
    [editor.window makeFirstResponder:previous ?: editor.superview];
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
    if (duration > 0) {
        CABasicAnimation *slide = [CABasicAnimation animationWithKeyPath:@"transform.translation.x"];
        slide.fromValue = entering ? @12 : @0;
        slide.toValue = entering ? @0 : @12;
        slide.duration = duration;
        slide.timingFunction = curve;
        [view.layer addAnimation:slide forKey:@"qcode.switch"];
    }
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

bool qcode_mount(void *raw, bool reduceMotion) {
    NSWindow *host = NSApp.keyWindow ?: NSApp.mainWindow;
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
        [center addObserverForName:NSWindowWillCloseNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
            if (note.object == editor.window) {
                qcode_backup();
                detach();
            }
        }];
        [center addObserverForName:NSApplicationWillTerminateNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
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
