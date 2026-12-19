// The server prices recorded tokens at public API rates, including subscription usage.
function total(tokens) {
    return tokens.input + tokens.output + tokens.reasoning + tokens.cache.read + tokens.cache.write;
}

function format(env, cost, unpriced, tokens) {
    if (cost == null || (tokens > 0 && unpriced >= tokens)) {
        return env.I18n.T("estimate.unavailable");
    }
    const amount = cost > 0 && cost < 0.01
        ? "<" + env.I18n.Number(0.01, { style: "currency" })
        : env.I18n.Number(cost, { style: "currency" });
    return unpriced > 0 ? amount + " (" + env.I18n.T("estimate.partial") + ")" : amount;
}

function forSession(env, session) {
    if (!session || !session.id) return null;
    const provider = session.modelId ? session.providerId : session.usageProviderId;
    const model = session.modelId || session.usageModelId;
    if (!model) return null;
    const path = "/api/experimental/session/stats?tools=none&session=" + env.Server.EncodeUri(session.id);
    // The native session version tracks usage, message count and idle transitions even at zero spend.
    const response = env.Server.Resource(path, session.version);
    const stats = response.json?.data;
    if (stats?.estimatedCost == null) return response.status === "loading" ? null : format(env);
    const models = stats.models.filter((item) =>
        item.model.providerID === provider && item.model.id === model);
    return format(
        env,
        models.reduce((sum, item) => sum + (item.estimatedCost ?? 0), 0),
        models.reduce((sum, item) => sum + (item.unpricedTokens ?? total(item.tokens)), 0),
        models.reduce((sum, item) => sum + total(item.tokens), 0)
    );
}

module.exports = { total, format, forSession };
