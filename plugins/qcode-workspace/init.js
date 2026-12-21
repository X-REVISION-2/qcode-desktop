const plugin = require("@opencode/plugin");
const ui = require("@opencode/ui");

module.exports = plugin.defineWindow((ctx) => {
    const Server = ctx.GetService("Server");
    const Sessions = ctx.GetService("Sessions");
    const Composer = ctx.GetService("Composer");
    const Tabs = ctx.GetService("Tabs");
    const Timeline = ctx.GetService("Timeline");
    const Dialog = ctx.GetService("Dialog");
    const Toast = ctx.GetService("Toast");
    const System = ctx.GetService("System");
    const Commands = ctx.GetService("Commands");
    const changed = ctx.CreateSignal();
    const titleEditor = ctx.CreateEditor("");
    const bodyEditor = ctx.CreateEditor("");
    let panel = { kind: "closed" };

    function target() {
        const session = Sessions.Routed();
        const tab = Tabs.List().find((item) => item.active);
        return { directory: Composer.Directory(), sessionId: session && session.id || undefined, server: tab && tab.server, tab: tab && tab.id };
    }

    function stillActive(t) {
        const current = target();
        return current.tab === t.tab && current.sessionId === t.sessionId && current.directory === t.directory && current.server === t.server;
    }

    async function request(t, action, fields) {
        const result = await Server.RequestAsync("POST", `/api/experimental/qcode/workspace?location%5Bdirectory%5D=${Server.EncodeUri(t.directory)}`,
            { action, sessionID: t.sessionId, ...fields }, { server: t.server });
        if (!result || !result.ok) throw new Error(result && (result.json && result.json.message || result.error) || "Qcode server unavailable");
        return result.json && (result.json.data || result.json) || {};
    }

    const option = (value, label, description) => ({ value, label, description });
    const select = (title, options, body, placeholder) => Dialog.SelectAsync({ title, options, body, placeholder });
    const notifyError = (err) => Toast.Error("Qcode workspace tools", String(err && err.message || err));

    function insert(t, text) {
        if (!stillActive(t)) throw new Error("The active composer changed. Reopen the tool in the intended session.");
        Composer.InsertText(text);
        Composer.Focus();
    }

    function setPanel(next) {
        panel = next;
        changed.Fire();
    }

    function report(t, title, text, attach, saveMarkdown = false) {
        bodyEditor.SetText(text);
        setPanel({ kind: "report", t, title, text, attach, saveMarkdown });
        Dialog.Open("workspace");
    }

    function edit(t, item, bundle = false) {
        titleEditor.SetText(item && item.title || "");
        bodyEditor.SetText(item && item.text || "");
        setPanel({ kind: "edit", t, item, bundle });
        Dialog.Open("workspace");
    }

    async function savePrompt(current) {
        try {
            const title = titleEditor.Text();
            const text = bodyEditor.Text();
            const saving = { ...current, kind: "saving" };
            setPanel(saving);
            try {
                await request(current.t, current.bundle ? "save-bundle" : "save-prompt", { id: current.item && current.item.id, title, text });
            } catch (err) {
                if (panel === saving) setPanel(current);
                throw err;
            }
            if (panel !== saving) return;
            Dialog.Close();
            Toast.Success(current.bundle ? "Context bundle saved" : "Prompt saved");
            if (current.bundle) await bundles(current.t);
            else await library(current.t, false);
        } catch (err) { notifyError(err); }
    }

    async function expand(t, template) {
        const names = [...new Set([...template.matchAll(/\{\{\s*([\w.-]+)\s*\}\}/g)].map((match) => match[1]))];
        const values = new Map();
        for (const name of names) {
            const value = await Dialog.PromptAsync({ title: `Value for ${name}`, confirmLabel: "Continue" });
            if (value == null) return;
            values.set(name, value);
        }
        insert(t, template.replace(/\{\{\s*([\w.-]+)\s*\}\}/g, (_, name) => values.get(name) || ""));
    }

    async function saveProfile(t, item) {
        if (!stillActive(t)) throw new Error("The active composer changed.");
        const model = Composer.Model();
        const agent = Composer.Agent();
        if (!model || !agent) throw new Error("Choose a model and agent first.");
        const title = await Dialog.PromptAsync({ title: "Save current task profile", initial: item && item.title || "", body: `${agent} · ${model.name} · ${model.variant || "Default effort"}`, confirmLabel: "Save" });
        if (title == null) return;
        await request(t, "save-profile", { id: item && item.id, title, agent, model: { providerID: model.providerId, id: model.modelId, variant: model.variant } });
        Toast.Success("Task profile saved");
    }

    async function library(t, profiles) {
        const title = profiles ? "Task profiles" : "Prompt library";
        const result = await request(t, profiles ? "profiles" : "prompts");
        const items = result.items || [];
        const picked = await select(title, [option("new", profiles ? "Save current task profile" : "New prompt"), ...items.map((item) => option(item.id, item.title, profiles && item.model ? `${item.agent} · ${item.model.providerID}/${item.model.id} · ${item.model.variant || "Default effort"}` : (item.text || "").slice(0, 120)))], undefined, `Search ${title.toLowerCase()}`);
        if (picked == null) return;
        if (picked === "new") return profiles ? saveProfile(t) : edit(t);
        const item = items.find((entry) => entry.id === picked);
        if (!item) return;
        const action = await select(item.title, [option("use", profiles ? "Apply profile" : "Insert prompt"), option("edit", profiles ? "Replace with current selections / rename" : "Edit prompt"), option("delete", "Delete")]);
        if (action === "use") {
            if (!profiles) return expand(t, item.text || "");
            if (!stillActive(t) || !item.model || !item.agent || !Composer.ApplyProfile(item.model.providerID, item.model.id, item.agent, item.model.variant)) throw new Error("The saved agent, model or reasoning effort is unavailable.");
            Composer.Focus();
            Toast.Success("Task profile applied", item.title);
        }
        if (action === "edit") return profiles ? saveProfile(t, item) : edit(t, item);
        if (action === "delete" && await Dialog.ConfirmAsync({ title: `Delete ${item.title}?`, destructive: true, confirmLabel: "Delete" })) {
            await request(t, profiles ? "delete-profile" : "delete-prompt", { id: item.id });
            Toast.Success("Deleted", item.title);
        }
    }

    async function controls(t, budget) {
        const result = await request(t, "policy");
        const policy = result.policy;
        const scope = t.sessionId ? "Session and subagents" : "Defaults for new sessions in this project";
        if (!policy) throw new Error("Session controls are unavailable.");
        if (budget) {
            const value = await Dialog.PromptAsync({ title: "Session spending limit (USD)", initial: policy.spendLimit == null ? "" : String(policy.spendLimit), body: `${scope}. Recorded usage: $${Number(result.cost || 0).toFixed(4)}. Leave blank to disable. In-flight requests can exceed this threshold.`, confirmLabel: "Save" });
            if (value == null) return;
            const limit = value.trim() ? Number(value) : null;
            if (limit !== null && (!Number.isFinite(limit) || limit <= 0)) throw new Error("Enter a positive dollar amount or leave blank.");
            await request(t, "set-policy", { policy: { spendLimit: limit } });
        } else {
            const choice = await select("Local-only sessions", [option("on", "Enable local-only", policy.localOnly ? "Current setting" : undefined), option("off", "Allow configured providers", !policy.localOnly ? "Current setting" : undefined)], `${scope}. Inference is restricted to loopback model endpoints on the server. Other tools may still use the network.`);
            if (choice == null) return;
            await request(t, "set-policy", { policy: { localOnly: choice === "on" } });
        }
        Toast.Success("Session controls saved");
        const session = Sessions.Routed();
        if (budget && t.sessionId && session && session.id === t.sessionId && session.status === "error" && await Dialog.ConfirmAsync({ title: "Resume failed session?", body: "Continue with the current model and the existing conversation.", confirmLabel: "Resume" })) {
            await request(t, "recover");
            Toast.Success("Session resumed");
        }
    }

    async function doctor(t) {
        const result = await request(t, "doctor");
        report(t, "Workspace Doctor", (result.items || []).map((item) => `${item.title}\n${item.description || ""}`).join("\n\n"), false);
    }

    async function handoff(t) {
        const result = await request(t, "handoff");
        report(t, "Session handoff", result.text || "No recorded context.", true);
    }

    async function search(t) {
        const query = await Dialog.PromptAsync({ title: "Search project conversations", placeholder: "Words in saved messages", confirmLabel: "Search" });
        if (!query || !query.trim()) return;
        const { items = [] } = await request(t, "search", { query });
        if (!items.length) return Dialog.AlertAsync({ title: "No matching messages", body: "Try another search term." });
        const choice = await select(`Matches for ${query}`, items.map((item) => option(item.id, item.title, item.description)), undefined, "Filter matches");
        const item = items.find((entry) => entry.id === choice);
        return openItem(t, item);
    }

    async function openItem(t, item) {
        if (!item || !item.sessionID) return;
        const tab = Tabs.Open({ server: t.server, sessionId: item.sessionID, directory: item.directory });
        if (tab && item.messageID) {
            // The host opens the tab asynchronously before the timeline can resolve the message.
            for (let attempt = 0; attempt < 30; attempt++) {
                await task.wait(0.1);
                if (Timeline.ScrollToMessage(item.sessionID, item.messageID, { highlight: true })) return;
            }
            Toast.Info("Session opened", "The matching message could not be located automatically.");
        }
    }

    async function secrets(t) {
        const result = await request(t, "secrets");
        report(t, "Credential scan", [result.text, ...(result.items || []).map((item) => `${item.title}\n${item.description}`)].join("\n\n"), false);
    }

    async function bookmarks(t) {
        const { items = [] } = await request(t, "bookmarks");
        const picked = await select("Session bookmarks", [...(t.sessionId ? [option("new", "Bookmark a message")] : []), ...items.map((item) => option(item.id, item.title, item.description))], undefined, "Search bookmarks");
        if (picked === "new") {
            const { items: candidates = [] } = await request(t, "bookmark-candidates");
            const id = await select("Choose a recent message", candidates.map((item) => option(item.id, item.title, item.description)));
            if (!id) return;
            const title = await Dialog.PromptAsync({ title: "Bookmark label", confirmLabel: "Save" });
            if (title == null) return;
            await request(t, "save-bookmark", { id, title });
            Toast.Success("Bookmark saved");
            return;
        }
        const item = items.find((entry) => entry.id === picked);
        if (!item) return;
        const action = await select(item.title, [option("open", "Jump to message"), option("delete", "Delete bookmark")]);
        if (action === "open") return openItem(t, item);
        if (action === "delete" && await Dialog.ConfirmAsync({ title: `Delete ${item.title}?`, destructive: true, confirmLabel: "Delete" })) {
            await request(t, "delete-bookmark", { id: item.id });
            Toast.Success("Bookmark deleted");
        }
    }

    async function bundles(t) {
        const { items = [] } = await request(t, "bundles");
        const picked = await select("Context bundles", [option("new", "New context bundle"), ...items.map((item) => option(item.id, item.title, (item.text || "").split("\n").join(", ")))], undefined, "Search bundles");
        if (picked === "new") return edit(t, undefined, true);
        const item = items.find((entry) => entry.id === picked);
        if (!item) return;
        const action = await select(item.title, [option("use", "Insert file references"), option("edit", "Edit bundle"), option("delete", "Delete bundle")]);
        if (action === "use") {
            if (!stillActive(t)) throw new Error("The active composer changed.");
            for (const file of (item.text || "").split("\n").filter(Boolean)) Composer.AttachFile({ path: file, origin: "file" });
            Composer.Focus();
            return;
        }
        if (action === "edit") return edit(t, item, true);
        if (action === "delete" && await Dialog.ConfirmAsync({ title: `Delete ${item.title}?`, destructive: true, confirmLabel: "Delete" })) {
            await request(t, "delete-bundle", { id: item.id });
            Toast.Success("Bundle deleted");
        }
    }

    async function progress(t) {
        if (!t.sessionId) throw new Error("Open a session first.");
        const result = await request(t, "progress");
        bodyEditor.SetText(result.text || "No progress available.");
        setPanel({ kind: "progress", t, title: "Session progress", text: result.text || "" });
        Dialog.Open("workspace");
        while (panel.kind === "progress" && panel.t === t) {
            await task.wait(2);
            if (panel.kind !== "progress" || panel.t !== t) return;
            const next = await request(t, "progress");
            if (panel.kind !== "progress" || panel.t !== t) return;
            bodyEditor.SetText(next.text || "");
            setPanel({ ...panel, text: next.text || "" });
        }
    }

    async function labels(t) {
        const result = await request(t, "labels");
        const items = result.items || [];
        const picked = await select("Project session labels", [...(t.sessionId ? [option("edit-labels", "Edit this session's labels", result.text || "No labels")] : []), ...items.map((item) => option(`tag:${item.id}`, item.title, item.description))], undefined, "Filter labels");
        if (picked === "edit-labels") {
            const text = await Dialog.PromptAsync({ title: "Session labels (comma separated)", initial: result.text || "", confirmLabel: "Save" });
            if (text == null) return;
            await request(t, "set-labels", { text });
            Toast.Success("Labels saved");
            return;
        }
        if (picked == null) return;
        const label = picked.slice(4);
        const { items: matches = [] } = await request(t, "label-sessions", { query: label });
        const id = await select(`Sessions labeled ${label}`, matches.map((item) => option(item.id, item.title, item.description)));
        return openItem(t, matches.find((item) => item.id === id));
    }

    async function history(t) {
        const { items = [] } = await request(t, "history");
        const picked = await select("Qcode command history", items.map((item) => option(item.id, item.title, item.description)), undefined, "Search recent commands");
        if (picked) Commands.Run(`qcode-workspace.${picked}`);
    }

    async function draftInfo(t, context) {
        const draft = JSON.parse(Composer.DraftContextJson());
        const result = await request(t, context ? "context" : "draft-check", draft);
        report(t, context ? "Context inspector" : "Draft credential check", [result.text, ...(result.items || []).map((item) => `${item.title}\n${item.description || ""}`)].join("\n\n"), false);
    }

    async function worktrees(t) {
        const { items = [] } = await request(t, "worktrees");
        const picked = await select("Git worktree overview", items.map((item) => option(item.id, item.title, item.description)), undefined, "Filter branches or paths");
        const item = items.find((entry) => entry.id === picked);
        if (item) report(t, item.title, item.description || "", false);
    }

    async function activity(t) {
        const { items = [] } = await request(t, "activity");
        const picked = await select("Session activity center", [option("refresh", "Refresh"), ...items.map((item) => option(item.id, item.title, item.description))], "Active and recently completed sessions across projects on this server.", "Filter by session, project or status");
        if (picked === "refresh") return activity(t);
        return openItem(t, items.find((item) => item.id === picked));
    }

    async function scrubExport(t) {
        const choice = await select("Scrubbed transcript export", [option("safe", "Mask credentials and paths; omit tool output"), option("paths", "Mask credentials; retain paths; omit tool output"), option("tools", "Mask credentials and paths; include tool output")], "Known credential patterns are masked. Review the preview for other sensitive information.");
        if (choice == null) return;
        const result = await request(t, "scrub-export", { redactPaths: choice !== "paths", includeTools: choice === "tools" });
        report(t, "Preview scrubbed Markdown — review before sharing", result.text || "", false, true);
    }

    async function pins(t) {
        const { items = [] } = await request(t, "pins");
        const picked = await select("Pinned Qcode commands", items.map((item) => option(item.id, item.title, item.description)), "Pinned commands appear first.", "Find a command");
        const item = items.find((entry) => entry.id === picked);
        if (!item) return;
        const action = await select(item.title, [...(item.text === "pinned" ? [option("run", "Open command")] : []), option("toggle", item.text === "pinned" ? "Unpin" : "Pin command")]);
        if (action === "run") return Commands.Run(`qcode-workspace.${item.id}`);
        if (action === "toggle") { await request(t, "toggle-pin", { id: item.id }); return pins(t); }
    }

    async function permissions(t) {
        const { items = [], text } = await request(t, "permission-history");
        const picked = await select("Permission history", items.map((item) => option(item.id, item.title, item.description)), text, "Find permission or decision");
        const item = items.find((entry) => entry.id === picked);
        if (item) report(t, item.title, `${item.description}\nRequest: ${item.text}`, false);
    }

    async function compare(t) {
        const { items = [] } = await request(t, "compare-candidates");
        const picked = await select("Compare with another session", items.map((item) => option(item.id, item.title, item.description)), undefined, "Search project sessions");
        if (picked == null) return;
        const result = await request(t, "compare", { id: picked });
        report(t, "Session comparison", result.text || "", false);
    }

    async function editTask(t, item) {
        const title = await Dialog.PromptAsync({ title: "Development task name", initial: item && item.title || "", confirmLabel: "Continue" });
        if (title == null) return;
        const query = await Dialog.PromptAsync({ title: "Project-relative working directory", initial: item && item.directory || ".", confirmLabel: "Continue" });
        if (query == null) return;
        const text = await Dialog.PromptAsync({ title: "Command to run manually", initial: item && item.text || "", confirmLabel: "Save" });
        if (text == null) return;
        await request(t, "save-dev-task", { id: item && item.id, title, query, text });
        Toast.Success("Development task saved");
    }

    async function devOutput(t, item) {
        let result = await request(t, "dev-task-output", { id: item.id });
        bodyEditor.SetText(result.text || "Waiting for output…");
        const current = { kind: "dev-output", t, id: item.id, title: `${item.title} · ${result.status || "Ready"}`, text: result.text || "" };
        setPanel(current); Dialog.Open("workspace");
        while (panel === current && result.status === "running") {
            await task.wait(1);
            if (panel !== current) return;
            result = await request(t, "dev-task-output", { id: item.id });
            if (panel !== current) return;
            current.title = `${item.title} · ${result.status || "Ready"}`;
            current.text = result.text || "";
            bodyEditor.SetText(current.text); changed.Fire();
        }
    }

    async function devTasks(t) {
        const { items = [] } = await request(t, "dev-tasks");
        const picked = await select("Project dev tasks", [option("new", "Save a development command"), ...items.map((item) => option(item.id, item.title, item.description))]);
        if (picked === "new") return editTask(t);
        const item = items.find((entry) => entry.id === picked);
        if (!item) return;
        const action = await select(item.title, [option("start", "Start task", item.text), option("output", "View live output"), option("stop", "Stop task"), option("edit", "Edit"), option("delete", "Delete")]);
        if (action === "start" && await Dialog.ConfirmAsync({ title: `Run ${item.title}?`, body: `${item.directory || "."}\n${item.text}`, confirmLabel: "Run" })) {
            await request(t, "start-dev-task", { id: item.id }); return devOutput(t, item);
        }
        if (action === "output") return devOutput(t, item);
        if (action === "stop") { await request(t, "stop-dev-task", { id: item.id }); Toast.Success("Task stopped"); }
        if (action === "edit") return editTask(t, item);
        if (action === "delete" && await Dialog.ConfirmAsync({ title: `Delete ${item.title}?`, destructive: true, confirmLabel: "Delete" })) { await request(t, "delete-dev-task", { id: item.id }); Toast.Success("Task deleted"); }
    }

    async function baseline(t) {
        const result = await request(t, "baseline");
        if (!result.items) {
            if (await Dialog.ConfirmAsync({ title: "Capture a workspace baseline?", body: result.text, confirmLabel: "Capture" })) {
                await request(t, "capture-baseline");
                Toast.Success("Baseline captured");
            }
            return;
        }
        report(t, "Workspace change baseline", `${result.text || ""}\n\n${result.items.map((item) => `${item.description}: ${item.title}`).join("\n") || "No changes since capture."}`, false);
    }

    async function watchCheck(t, id) {
        const running = { kind: "check", t, id, title: "Verification running" };
        bodyEditor.SetText("Waiting for command output…");
        setPanel(running);
        Dialog.Open("workspace");
        try {
            while (panel === running) {
                const result = await request(t, "check-result", { id });
                if (panel !== running) return;
                if (result.status !== "running") {
                    bodyEditor.SetText(result.text || "No output available.");
                    setPanel({ kind: "report", t, title: `Verification: ${result.status || "unknown"}`, text: result.text || "", attach: true });
                    return;
                }
                await task.wait(1);
            }
        } catch (err) {
            if (panel === running) {
                Dialog.Close();
                notifyError(err);
            }
        }
    }

    async function verification(t) {
        const result = await request(t, "checks");
        const items = result.items || [];
        if (!items.length) return Dialog.AlertAsync({ title: "No checks discovered", body: "Open a project with test, lint, or build commands in its manifest." });
        const choice = await select("Verification dashboard", items.map((item) => option(item.id, item.title, item.description)), "Select a check to run on the Qcode server, or reopen a recent result.", "Filter checks");
        if (choice == null) return;
        if (choice.startsWith("run:")) return watchCheck(t, choice.slice(4));
        const started = await request(t, "run-check", { id: choice });
        if (started.id) return watchCheck(t, started.id);
    }

    async function recover(t) {
        if (!t.sessionId) throw new Error("Open a failed session first.");
        const result = await Server.RequestAsync("GET", `/api/model?location%5Bdirectory%5D=${Server.EncodeUri(t.directory)}`, undefined, { server: t.server });
        if (!result.ok) throw new Error("Could not load models.");
        const models = (result.json.data || result.json || []).filter((model) => model.capabilities && model.capabilities.tools);
        const choice = await select("Recover with another model", models.map((model, i) => option(String(i), model.name, `${model.providerID}/${model.id}`)), "Continue from the existing conversation and completed tool results.", "Search models");
        if (choice == null) return;
        const model = models[Number(choice)];
        let variant;
        if ((model.variants || []).length) {
            const selected = await select("Reasoning effort", [option("default", "Default"), ...model.variants.map((item) => option(item.id, item.id))]);
            if (selected == null) return;
            if (selected !== "default") variant = selected;
        }
        await request(t, "recover", { model: { providerID: model.providerID, id: model.id, variant } });
        if (stillActive(t)) Composer.SetModel(model.providerID, model.id, variant || "default");
        Toast.Success("Recovery started");
    }

    ctx.AddDialog({
        id: "workspace", title: "Qcode workspace tools", size: "large", layer: "standard",
        onDismiss: () => setPanel({ kind: "closed" }),
        render: (view) => view.Memo("qcode-workspace", `${changed.Version()}:${titleEditor.Version()}:${bodyEditor.Version()}`, () => {
            const current = panel;
            if (current.kind === "closed") return null;
            const button = (key, text, onPress, variant = "neutral") => ui.button({ key, text, onPress, variant });
            if (current.kind === "edit" || current.kind === "saving") {
                const busy = current.kind === "saving";
                const noun = current.bundle ? "context bundle" : "prompt";
                return ui.col({ key: "edit", w: "full", h: "full", pad: 16, gap: 12 }, [
                    ui.text(`${current.item ? "Edit" : "New"} ${noun}`, { size: 16, weight: 600, color: "text-strong" }),
                    ui.field({ key: "name", editor: titleEditor, placeholder: "Name", label: "Name", w: "full", readOnly: busy }),
                    ui.text(current.bundle ? "Enter project-relative files, one per line." : "Use {{placeholder}} to ask for values when inserting the prompt.", { size: 12, color: "text-muted", wrap: true }),
                    ui.field({ key: "prompt", editor: bodyEditor, placeholder: current.bundle ? "src/index.ts" : "Prompt text", label: current.bundle ? "File paths" : "Prompt text", multiline: true, w: "full", grow: 1, minH: 0, readOnly: busy }),
                    ui.row({ key: "actions", w: "full", gap: 8 }, [button("close", "Cancel", () => Dialog.Close()), ui.button({ key: "save", text: busy ? "Saving…" : `Save ${noun}`, variant: "primary", disabled: busy, onPress: () => savePrompt(current) })]),
                ]);
            }
            const check = current.kind === "check";
            const actions = [button("close", "Close", () => Dialog.Close())];
            if (current.kind === "dev-output") actions.push(button("stop", "Stop task", async () => { try { await request(current.t, "stop-dev-task", { id: current.id }); } catch (err) { notifyError(err); } }, "danger"));
            if (check) actions.push(button("cancel", "Cancel check", async () => { try { await request(current.t, "cancel-check", { id: current.id }); } catch (err) { notifyError(err); } }, "danger"));
            else {
                actions.push(button("copy", "Copy", () => { System.CopyText(current.text); Toast.Success("Copied"); }));
                if (current.saveMarkdown) actions.push(button("save-md", "Save Markdown", async () => { try { if (await System.SaveFileAsAsync("qcode-session.md", current.text)) Toast.Success("Markdown saved"); } catch (err) { notifyError(err); } }, "primary"));
                if (current.attach) actions.push(button("insert", "Insert into composer", () => { try { insert(current.t, current.text); Dialog.Close(); } catch (err) { notifyError(err); } }, "primary"));
            }
            return ui.col({ key: "report", w: "full", h: "full", pad: 16, gap: 12 }, [
                ui.text(current.title, { size: 16, weight: 600, color: "text-strong" }),
                ui.field({ key: "report-text", editor: bodyEditor, label: current.title, multiline: true, readOnly: true, mono: true, w: "full", grow: 1, minH: 0 }),
                ui.row({ key: "actions", w: "full", gap: 8 }, actions),
            ]);
        }),
    });

    ctx.AddTheme({ id: "glacier", name: "Glacier", light: { palette: { neutral: "#eaf3fc", ink: "#192b42", primary: "#256aa1", success: "#227749", warning: "#946018", error: "#b62e45", info: "#256aa1" } }, dark: { palette: { neutral: "#0a1526", ink: "#eef7ff", primary: "#82d5ff", success: "#a4e1bb", warning: "#edc17e", error: "#ff8c9a", info: "#82d5ff", interactive: "#82d5ff" }, overrides: { "syntax-keyword": "#b7a0ff", "syntax-string": "#a4e1bb", "syntax-comment": "#7994ad", "syntax-type": "#a3c9ff", "syntax-variable": "#e2aaf0", "syntax-punctuation": "#d5e7f7" } } });

    const commands = [
        ["local-only", "Local-only sessions", (t) => controls(t, false)],
        ["doctor", "Workspace Doctor", doctor],
        ["budget", "Session spending limit", (t) => controls(t, true)],
        ["prompts", "Prompt library", (t) => library(t, false)],
        ["handoff", "Session handoff", handoff, true],
        ["verify", "Verification dashboard", verification],
        ["search-sessions", "Search conversations", search],
        ["baseline", "Workspace change baseline", baseline, true],
        ["profiles", "Task profiles", (t) => library(t, true)],
        ["recover", "Recover with another model", recover, true],
        ["secrets", "Scan pending changes for credentials", secrets],
        ["bookmarks", "Session bookmarks", bookmarks],
        ["bundles", "Context bundles", bundles],
        ["progress", "Session progress", progress, true],
        ["labels", "Project session labels", labels],
        ["command-history", "Qcode command history", history],
        ["focus", "Toggle focus mode", () => Commands.Run("qcode.focus-mode")],
        ["draft-check", "Draft credential check", (t) => draftInfo(t, false)],
        ["context", "Context inspector", (t) => draftInfo(t, true)],
        ["worktrees", "Git worktree overview", worktrees],
        ["activity", "Session activity center", activity],
        ["scrub-export", "Scrubbed transcript export", scrubExport, true],
        ["pins", "Pinned Qcode commands", pins],
        ["permission-history", "Permission history", permissions, true],
        ["compare", "Compare sessions", compare, true],
        ["dev-tasks", "Project dev tasks", devTasks],
    ];
    for (const [id, title, run, requiresSession] of commands) {
        ctx.AddCommand({ id, title, group: "Qcode", slash: { name: id }, ...(id === "focus" ? { bind: "mod+alt+z", editable: true } : {}), requiresSession: Boolean(requiresSession), enabled: () => Composer.Active(), run: async () => {
            try {
                const t = target();
                if (!t.directory) throw new Error("Open a project first.");
                await run(t);
                if (id !== "command-history") await request(t, "record-command", { id }).catch(() => undefined);
            } catch (err) { notifyError(err); }
        } });
    }
});
