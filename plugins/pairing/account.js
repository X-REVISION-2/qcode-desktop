// The CLI owns the local OAuth setup and sessions for connected computers.
// Only this app-side plugin passes per-computer credentials to Servers.
module.exports = function account(ctx, changed) {
    const Process = ctx.GetService("Process");
    const System = ctx.GetService("System");
    const source = ctx.AddServerSource({ id: "google", title: "qcode", order: 3 });
    let state = { phase: "loading" };
    let refresh = null;

    function transition(next) {
        state = next;
        changed();
    }

    async function run(action, origin) {
        const args = ["account", action, "--desktop"];
        if (origin) args.push("--origin", origin);
        const result = await Process.RunAsync({
            program: "opencode", args,
            timeout: action === "finish" ? 620 : 90,
        });
        if (!result.ok) throw new Error(action);
        return result.stdout.trim() ? JSON.parse(result.stdout) : null;
    }

    async function update(action, origin) {
        if (state.phase === "disposed" || state.phase === "busy" || state.phase === "approve") return;
        if (refresh != null) {
            task.cancel(refresh);
            refresh = null;
        }
        transition({ ...state, phase: "busy", error: null });
        try {
            if (action === "login") {
                const login = await run("login", origin);
                if (state.phase === "disposed") return;
                transition({ ...state, phase: "approve", code: login.code, approval: login.url });
                System.OpenExternal(login.url);
                await run("finish");
            } else if (action === "enable") {
                const setup = await run("enable");
                if (setup && setup.url) System.OpenExternal(setup.url);
            } else if (action !== "status") {
                await run(action);
            }
            const status = await run("status");
            const machines = status.clients ? await run("list") : [];
            if (state.phase === "disposed") return;
            source.SetEntries(machines.map(item => ({
                id: item.id, name: item.name, label: "qcode",
                state: item.online ? "ready" : "stopped",
                listed: item.online,
                ...(item.online ? { http: { url: item.url, password: item.password } } : {}),
            })), true);
            transition({
                ...status, phase: "ready",
                machines: machines.map(item => ({ id: item.id, name: item.name, online: item.online })),
            });
        } catch {
            if (state.phase === "disposed") return;
            transition({ ...state, phase: "ready", error: action });
        }
        refresh = task.delay(state.sharing && !state.owner ? 5 : 60, () => {
            refresh = null;
            update("status");
        });
    }

    ctx.Disposing.Connect(() => {
        state = { phase: "disposed" };
        if (refresh != null) task.cancel(refresh);
    });
    return {
        read: () => state,
        request: (action, origin) => {
            if (["login", "logout", "enable", "disable", "status"].includes(action))
                task.spawn(() => update(action, origin));
        },
    };
};
