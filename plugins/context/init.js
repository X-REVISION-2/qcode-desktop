// Built-in Context plugin: compact usage popover, raw context dialog, and the unified Context
// tab (compact proportional Map + temporal strip + granular Ledger). Its `session.header` ring
// trigger is rendered natively by the desktop shell and wakes this plugin on demand.

const plugin = require("@opencode/plugin");
const indicator = require("./indicator");
const tab = require("./tab");
const estimate = require("./estimate");
const ui = require("@opencode/ui");

module.exports = plugin.defineWindow((ctx) => {
    const I18n = ctx.GetService("I18n");
    const Dialog = ctx.GetService("Dialog");
    let statsVersion = 0;
    let handle = null;
    const state = {
        open: {},
        toggles: 0,
        export: { kind: "idle" },
        session: null,
        parsed: {},
        pages: {},
    };
    const env = {
        Sessions: ctx.GetService("Sessions"),
        Models: ctx.GetService("Models"),
        Server: ctx.GetService("Server"),
        Images: ctx.GetService("Images"),
        I18n,
        Theme: ctx.GetService("Theme"),
        Toast: ctx.GetService("Toast"),
        Workspace: ctx.GetService("Workspace"),
        Layout: ctx.GetService("Layout"),
        Popover: ctx.GetService("Popover"),
        Dialog: ctx.GetService("Dialog"),
        System: ctx.GetService("System"),
        state: null,
        refresh: () => {
            changed.Fire();
        },
    };

    function applyHot(target, saved) {
        if (typeof saved.selectedCat === "string") target.selectedCat = saved.selectedCat;
        if (saved.timeMode === "added" || saved.timeMode === "total" || saved.timeMode === "cache") {
            target.timeMode = saved.timeMode;
        }
    }

    function ensureTab() {
        const mod = loadTab();
        if (env.state === null) {
            env.state = mod.newState();
            if (pendingHot !== null) {
                applyHot(env.state, pendingHot);
                pendingHot = null;
            }
        }
        return mod;
    }

    ctx.BindHotState(
        () => {
            if (env.state !== null) {
                return { selectedCat: env.state.selectedCat, timeMode: env.state.timeMode };
            }
            return {
                selectedCat: pendingHot && typeof pendingHot.selectedCat === "string" ? pendingHot.selectedCat : null,
                timeMode:
                    pendingHot &&
                    (pendingHot.timeMode === "added" || pendingHot.timeMode === "total" || pendingHot.timeMode === "cache")
                        ? pendingHot.timeMode
                        : "added",
            };
        },
        (saved) => {
            if (saved && typeof saved === "object") {
                if (env.state !== null) {
                    applyHot(env.state, saved);
                } else {
                    pendingHot = saved;
                }
            }
        }
    );

    ctx.AddPopover({
        id: "usage",
        title: I18n.T("usage.view"),
        render: (view, props) => indicator.menu(env, view, props),
    });

    ctx.AddCommand({
        id: "stats",
        title: I18n.T("estimate.stats"),
        slash: { name: "stats" },
        run: () => {
            statsVersion += 1;
            Dialog.Open("stats");
        },
    });

    ctx.AddDialog({
        id: "stats",
        title: I18n.T("estimate.stats"),
        size: "normal",
        render: () => {
            const now = new Date();
            const from = new Date(now.getFullYear(), 0, 1).getTime();
            const response = env.Server.Resource(`/api/experimental/session/stats?from=${from}&tools=none`, statsVersion);
            const stats = response.json?.data;
            if (response.status !== "ready" || !stats) {
                return ui.col({ pad: 16 }, [ui.text(I18n.T(
                    response.status === "loading" ? "estimate.loading" : "estimate.error"
                ))]);
            }
            return ui.col({ pad: 16, gap: 12 }, [
                ui.text(I18n.T("estimate.year"), { color: "text-muted" }),
                ui.text(estimate.format(env, stats.estimatedCost, stats.unpricedTokens ?? 0, estimate.total(stats.tokens)),
                    { size: 28, color: "text-strong", tabular: true }),
                ui.text(I18n.T("estimate.title"), { color: "text-muted" }),
                ui.row({ gap: 8 }, [
                    ui.text(I18n.T("usage.tokens")),
                    ui.spacer(),
                    ui.text(I18n.Number(estimate.total(stats.tokens)), { tabular: true }),
                ]),
                ui.row({ gap: 8 }, [
                    ui.text(I18n.T("stats.totalCost")),
                    ui.spacer(),
                    ui.text(I18n.Number(stats.cost, { style: "currency" }), { tabular: true }),
                ]),
            ]);
        },
    });

    // Opened from its header button, so it has no New tab card (Desktop gives it no menu item).
    handle = ctx.AddPanel({
        id: "main",
        title: I18n.T("tab.title"),
        description: I18n.T("mobile.title"),
        icon: "status",
        launcher: false,
        first: true,
        fallback: true,
        mobile: { title: I18n.T("mobile.title"), order: 40, kind: "menu", icon: "status" },
        render: (view, props) => ensureTab().panel(env, view, props),
        label: (view, props) => indicator.label(env, view, props),
    });
});