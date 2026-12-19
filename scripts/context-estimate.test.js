import { expect, mock, test } from "bun:test";

// The native plugin host supplies these modules in the app. Use the same view
// functions with an in-memory node tree and a demo server response.
const node = (kind) => (props, children) => ({ kind, props, children });
mock.module("@opencode/ui", () => ({
    row: node("row"), col: node("col"), box: node("box"), text: node("text"),
    metric: node("metric"), spacer: node("spacer"), progressCircle: node("circle"),
}));
mock.module("@opencode/plugin", () => ({ defineWindow: (init) => init }));

const estimate = require("../plugins/context/estimate");
const indicator = require("../plugins/context/indicator");
const init = require("../plugins/context/init");
const labels = require("../plugins/context/locales/en.json");

const tokens = { input: 100_000, output: 10_000, reasoning: 5_000, cache: { read: 10_000, write: 5_000 } };
const model = { providerID: "openai", id: "demo" };
const stats = {
    cost: 0, estimatedCost: 3, unpricedTokens: 0, tokens,
    models: [
        { model, tokens, estimatedCost: 0.75, unpricedTokens: 0 },
        { model: { ...model, variant: "high" }, tokens, estimatedCost: 0.25, unpricedTokens: 0 },
        { model: { ...model, id: "other" }, tokens, estimatedCost: 2, unpricedTokens: 0 },
    ],
};
const session = {
    id: "ses_demo", modelId: "demo", providerId: "openai",
    cost: 0, usageMessageId: "msg_demo_1", version: 1,
    usage: { input: 100_000, output: 10_000, reasoning: 5_000, cacheRead: 10_000, cacheWrite: 5_000 },
};

function demo() {
    const requests = [];
    const env = {
        Sessions: { Get: () => session, Routed: () => session },
        Models: { Get: () => ({ paid: false, modelName: "Demo", contextLimit: 200_000 }) },
        Server: {
            EncodeUri: encodeURIComponent,
            Resource: (path, version) => {
                requests.push({ path, version });
                return { status: "ready", json: { data: stats } };
            },
        },
        I18n: {
            T: (key) => labels[key] ?? key,
            Number: (value, options) => new Intl.NumberFormat("en-US", {
                currency: "USD", ...options,
            }).format(value),
        },
        Theme: { Current: () => ({ id: "demo" }), IsDark: () => true },
        Popover: { IsOpen: () => false },
    };
    return { env, requests };
}

test("desktop displays subscription estimate in the real session header and narrow usage menu", () => {
    const { env, requests } = demo();
    const view = { Memo: (_key, _version, render) => render() };
    expect(JSON.stringify(indicator.header(env, view, { sessionId: session.id }))).toContain("est. API $1.00");
    expect(JSON.stringify(indicator.menu(env, view, {}))).toContain("$1.00");
    expect(estimate.forSession(env, { ...session, modelId: "other" })).toBe("$2.00");
    expect(estimate.format(env, 1, 1, 100)).toBe("$1.00 (partial)");
    expect(estimate.format(env, 0, 100, 100)).toBe("Unavailable");
    expect(requests[0].path).toContain("session=ses_demo");
    estimate.forSession(env, { ...session, usageMessageId: "msg_demo_2", version: 2 });
    expect(requests.at(-1).version).not.toBe(requests[0].version);
});

test("desktop /stats opens the total API estimate using demo data", () => {
    const { env, requests } = demo();
    const dialogs = {};
    const commands = {};
    let opened;
    init({
        GetService: (name) => name === "Dialog" ? { Open: (id) => { opened = id; } } : env[name],
        BindHotState: () => {},
        AddSlot: () => {},
        AddPopover: () => {},
        AddPanel: () => {},
        AddCommand: (command) => { commands[command.id] = command; },
        AddDialog: (dialog) => { dialogs[dialog.id] = dialog; },
    });
    expect(commands.stats.slash.name).toBe("stats");
    commands.stats.run();
    expect(opened).toBe("stats");
    expect(JSON.stringify(dialogs.stats.render())).toContain("$3.00");
    expect(requests.at(-1).path).toContain("tools=none");
    expect(requests.at(-1).path).not.toContain("session=");
});
