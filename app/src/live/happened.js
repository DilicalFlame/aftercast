// What happened, in words: [icon, text] of an event of the log, or null for the engine's own.
export function said(e) {
  const d = e.data ?? {};
  switch (e.type) {
    case "stream.status": return d.status === "live" ? ["live", "YouTube is live"] : null;
    case "stream.ended": return ["live", "The stream ended"];
    case "obs.scene": return ["layers", `Scene changed to ${d.to}`];
    case "obs.stream": return { started: ["live", "OBS began sending"], stopped: ["live", "OBS stopped sending"], reconnecting: ["warn", "OBS lost the connection"] }[d.state] ?? null;
    case "obs.record": return { started: ["rec", "OBS began recording"], stopped: ["rec", "OBS stopped recording"], paused: ["pause", "Recording paused"], resumed: ["rec", "Recording goes on"] }[d.state] ?? null;
    case "obs.mute": return d.muted ? ["mute", `${d.input} is off`] : ["mic", `${d.input} is on`];
    case "checkpoint": return ["flag", `Chapter "${d.title}"`];
    case "mark": return ["star", d.label ? `Marked "${d.label}"` : "Marked this moment"];
    case "note": return ["note", d.text];
    case "retake": return ["cut", `Cut ${Math.round((Date.parse(d.to) - Date.parse(d.from)) / 1000)} seconds`];
    case "brb.start": return ["cup", "Took a break"];
    case "brb.end": return ["cup", "Back from a break"];
    case "privacy.start": return ["lock", "Your screen was hidden"];
    case "privacy.end": return ["eye", "Your screen shows again"];
    case "question.add": return d.support ? (d.support.kind === "membership" ? ["plus", `${d.author} became a member`] : ["heart", `${d.author} sent ${d.support.label.replace(/\.00$/, "")}`]) : ["chat", `${d.author} asked a question`];
    case "question.answered": return ["check", "Answered"];
    case "desc.pushed": return ["note", "Description sent to YouTube"];
    case "desc.push_failed": return ["warn", "The description was not sent"];
    case "title.pushed": return ["text", `Title set to "${d.title}"`];
    case "latency.measured": return ["clock", `Viewers are ${d.latency_s.toFixed(1)} s behind`];
    case "service.error": return ["warn", `${{ obs: "OBS", youtube: "YouTube", chat: "The chat" }[d.service] ?? d.service} does not answer`];
    default: return null;
  }
}
