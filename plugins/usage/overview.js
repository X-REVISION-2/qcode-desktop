// Usage across saved provider accounts and locally recorded sessions.
const ui = require("@opencode/ui");

function text(value, options = {}) {
    return ui.text(value, { size: 13, color: "text-chrome", wrap: true, ...options });
}

function panel(children) {
    return ui.frame({ w: "full", pad: 14, gap: 10, radius: 8, fill: "bg-base", border: "border-base", borderWidth: 0.5 }, children);
}

function amount(I18n, value, currency) {
    return I18n.Number(value, currency ? { style: "currency", currency, maxFraction: 4, localePattern: true } : { maxFraction: 4 });
}

function meter(I18n, item) {
    const remaining = typeof item.usedPercent === "number" ? Math.max(0, Math.min(100, 100 - item.usedPercent)) : null;
    const detail = [];
    if (typeof item.used === "number") {
        const used = amount(I18n, item.used, item.currency);
        const limit = typeof item.limit === "number" ? ` of ${amount(I18n, item.limit, item.currency)}` : "";
        detail.push(`${used}${limit} used`);
    }
    if (typeof item.resetsAt === "number") {
        detail.push(`Resets ${I18n.Date(item.resetsAt, "monthDay")}, ${I18n.Date(item.resetsAt, "time")}`);
    }
    const ink = remaining === 0 ? "status-danger-strong" : "text-chrome";
    return ui.col({ w: "full", gap: 5 }, [
        ui.row({ w: "full", align: "center", gap: 10 }, [
            text(item.label, { grow: 1, minW: 0, weight: "medium" }),
            remaining != null ? text(`${Math.round(remaining)}% left`, { color: ink, weight: "medium", tabular: true, wrap: false }) : null,
        ]),
        remaining != null ? ui.row({ w: "full", h: 8, radius: 3, fill: "surface-3", clip: true }, [
            ui.box({ h: 8, grow: remaining / 100, fill: remaining === 0 ? "status-danger-strong" : "surface-inverse" }),
            ui.spacer({ grow: 1 - remaining / 100 }),
        ]) : null,
        detail.length ? text(detail.join(" · "), { color: "text-muted", size: 12, tabular: true }) : null,
    ]);
}

function account(I18n, item, callbacks) {
    const method = item.method === "oauth" ? "Account" : item.method === "external" ? "External credentials" : "API key";
    const headline = item.label === item.provider ? item.provider : `${item.provider} · ${item.label}`;
    const subtitle = [method, item.plan, item.active ? "Active" : "Saved"].filter(Boolean).join(" · ");
    const children = [
        ui.col({ w: "full", gap: 3 }, [text(headline, { weight: "medium", size: 14 }), text(subtitle, { color: "text-muted", size: 12 })]),
    ];
    if (item.status === "available" && Array.isArray(item.meters)) {
        for (const window of item.meters) children.push(meter(I18n, window));
    } else {
        children.push(text(item.status === "unsupported" ? "Live quota unavailable for this provider. See recorded usage below." : "Provider did not return a quota for this connection.", { color: "text-muted" }));
    }
    if (typeof item.usageURL === "string") {
        children.push(ui.button({ text: "Manage usage", variant: "neutral", size: "small", onPress: () => callbacks.external(item.usageURL) }));
    }
    return panel(children);
}

function recorded(I18n, models, accounts) {
    const providers = new Map();
    const names = new Map(accounts.map((item) => [item.integrationID, item.provider]));
    for (const model of models) {
        const id = model.model.providerID;
        const tokens = model.tokens;
        const total = tokens.input + tokens.output + tokens.reasoning + tokens.cache.read + tokens.cache.write;
        if (total === 0 && model.cost === 0) continue;
        const row = providers.get(id) || { id, tokens: 0, cost: 0 };
        row.tokens += total;
        row.cost += model.cost;
        providers.set(id, row);
    }
    const rows = [...providers.values()].sort((a, b) => b.tokens - a.tokens || a.id.localeCompare(b.id));
    if (rows.length === 0) return panel([text("No usage recorded.", { color: "text-muted" })]);
    const tokens = rows.reduce((sum, row) => sum + row.tokens, 0);
    const cost = rows.reduce((sum, row) => sum + row.cost, 0);
    const value = (label, value) => ui.col({ grow: 1, gap: 3, minW: 0 }, [
        text(label, { color: "text-muted", size: 12 }), text(value, { size: 21, weight: "medium", tabular: true }),
    ]);
    return panel([
        ui.row({ w: "full", gap: 16 }, [value("Recorded tokens", I18n.Number(tokens)), value("Recorded cost", amount(I18n, cost, "USD"))]),
        ui.box({ w: "full", h: 0.5, fill: "border-base" }),
        ...rows.map((row) => ui.row({ w: "full", gap: 10, align: "center" }, [
            text(names.get(row.id) || row.id, { grow: 1, minW: 0 }),
            text(`${I18n.Number(row.tokens)} tokens`, { color: "text-muted", tabular: true, wrap: false }),
            text(amount(I18n, row.cost, "USD"), { weight: "medium", tabular: true, wrap: false }),
        ])),
        text("Subscription or unpriced usage may have $0 recorded cost.", { size: 12, color: "text-muted" }),
    ]);
}

function quotaProviders(accounts) {
    return accounts.map((account, index) => {
        const siblings = accounts.filter((item) => item.integrationID === account.integrationID);
        const name = account.label;
        const sameName = siblings.filter((item) => item.label === name);
        const identity = sameName.length > 1 && account.identity && account.identity !== name ? ` · ${account.identity}` : "";
        const duplicates = sameName.filter((item) => item.identity === account.identity);
        const status = siblings.length > 1 && account.active ? " · Active" : duplicates.length > 1 ? ` · Saved ${duplicates.indexOf(account) + 1}` : "";
        const detail = siblings.length > 1 || name !== account.provider ? `${name}${identity}${status}` : null;
        return {
            account,
            id: account.connectionID || (siblings.length > 1 ? `${account.integrationID}:${index}` : account.integrationID),
            detail,
            metrics: account.status === "available" ? account.meters.map((meter) => ({
                meter,
                remaining: typeof meter.usedPercent === "number" && Number.isFinite(meter.usedPercent)
                    ? Math.max(0, Math.min(100, 100 - meter.usedPercent)) : null,
            })) : [],
        };
    });
}

function selectMetric(provider, label) {
    const metrics = provider?.metrics.filter((item) => item.remaining != null) || [];
    return metrics.find((item) => item.meter.label === label)
        || metrics.find((item) => item.meter.window === "7d")
        || metrics[0];
}

function metricName(meter) {
    return { "5-hour limit": "5h", "Weekly limit": "7d", "Monthly limit": "Monthly" }[meter.label] || meter.label;
}

function providerMenu(I18n, state, providers, selected, metric, chooseProvider, chooseMetric) {
    const check = (on) => ui.box({ w: 16, h: 16, center: true }, [on ? ui.icon("check", { size: 14, color: "icon-base" }) : null]);
    const ordered = [...providers].sort((a, b) =>
        Number(b.account.integrationID === selected?.account.integrationID) - Number(a.account.integrationID === selected?.account.integrationID));
    const rows = ordered.map((item) => {
        const id = item.id;
        const on = id === selected?.id;
        return ui.row({
            key: `weekly-provider-${id}`, role: "button", label: item.detail ? `${item.account.provider} · ${item.detail}` : item.account.provider,
            w: "full", minH: item.detail ? 44 : 30, px: 8, gap: 8, align: "center", radius: 5,
            hover: "surface-hover", onPress: () => chooseProvider(id),
        }, [
            check(on), ui.col({ grow: 1, minW: 0, gap: 2 }, [
                text(item.account.provider),
                item.detail ? text(item.detail, { color: "text-muted", size: 11 }) : null,
            ]),
            !selectMetric(item) ? text("Unavailable", { color: "text-muted", size: 12 }) : null,
        ]);
    });
    const metricRows = (selected?.metrics || []).map((item, index) => {
        const name = metricName(item.meter);
        const on = item.meter.label === metric?.meter.label;
        const value = item.remaining != null ? `${Math.round(item.remaining)}% left`
            : typeof item.meter.used === "number" ? amount(I18n, item.meter.used, item.meter.currency) : "Unavailable";
        const interactive = item.remaining != null ? { role: "button", label: `${name} · ${value}`, hover: "surface-hover", onPress: () => chooseMetric(item.meter.label) } : {};
        return ui.row({
            key: `usage-metric-${index}`, w: "full", minH: 30, px: 8, gap: 8,
            align: "center", radius: 5, ...interactive,
        }, [
            check(on), text(name, { grow: 1, minW: 0 }),
            text(value, { color: "text-muted", size: 12, tabular: true, wrap: false }),
        ]);
    });
    return ui.col({ w: 268, pad: 5, radius: 8, fill: "surface-1", shadow: "floating" }, [
        ui.box({ px: 8, py: 6 }, [text("Provider", { weight: "medium" })]),
        ...(rows.length ? [ui.col({ w: "full", maxH: 200, scrollY: true }, rows)] : [ui.box({ pad: 8 }, [
            text(state.status === "loading" ? "Checking providers…" : state.status === "failed" ? "Could not load providers." : "No connected providers.", { color: "text-muted" }),
        ])]),
        ...(selected ? [
            ui.box({ w: "full", h: 0.5, mt: 4, fill: "border-base" }),
            ui.box({ px: 8, py: 6 }, [text("Ring metric", { weight: "medium" })]),
            ...(metricRows.length ? [ui.col({ w: "full", maxH: 240, scrollY: true }, metricRows)] : [
                ui.box({ px: 8, py: 6 }, [text("No usage limits available.", { color: "text-muted", size: 12 })]),
            ]),
        ] : []),
    ]);
}

function render(I18n, state, callbacks) {
    const accounts = state.accounts.status === "ready" ? state.accounts.value : [];
    const loading = (message) => ui.row({ w: "full", align: "center", gap: 8, py: 10 }, [ui.loader({}), text(message, { color: "text-muted" })]);
    const error = (message) => panel([text(message, { color: "text-muted" })]);
    return ui.col({ w: "full", h: "full" }, [
        ui.dialogHeader({ title: I18n.T("usage.title"), closeLabel: I18n.T("ui.common.close") }),
        ui.row({ w: "full", px: 16, pb: 12, align: "center", gap: 8 }, [
            ui.spacer({ grow: 1 }),
            ui.button({ key: "console-limits", text: "Console limits", variant: "neutral", onPress: callbacks.details }),
            ui.button({ key: "refresh-usage", text: "Refresh", variant: "neutral", onPress: callbacks.refresh }),
        ]),
        ui.col({ key: "usage-overview-scroll", w: "full", grow: 1, minH: 0, scrollY: true, px: 16, pb: 16, gap: 16 }, [
            ui.col({ w: "full", gap: 8 }, [
                text("Accounts & API keys", { size: 14, weight: "medium" }),
                ...(state.accounts.status === "loading" ? [loading("Checking live provider limits…")] :
                    state.accounts.status === "failed" ? [error("Could not load account usage. Refresh to retry.")] :
                    accounts.length === 0 ? [error("No connected accounts. Connect a provider to see its limits.")] :
                    accounts.map((item) => account(I18n, item, callbacks))),
            ]),
            ui.col({ w: "full", gap: 8 }, [
                text("Recorded usage · Last 30 days", { size: 14, weight: "medium" }),
                text("Across projects on this server, grouped by provider.", { size: 12, color: "text-muted" }),
                state.stats.status === "loading" ? loading("Loading usage history…") :
                    state.stats.status === "failed" ? error("Could not load recorded usage. Refresh to retry.") :
                    recorded(I18n, state.stats.value, accounts),
            ]),
        ]),
    ]);
}

module.exports = { render, quotaProviders, selectMetric, metricName, providerMenu };
