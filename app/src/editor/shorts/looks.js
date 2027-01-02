// What a short can be and look like: the lists its page offers.
export const KINDS = [["short", "Shorts"], ["clip", "Clips"], ["topic", "Topics"]];
// How far the owner is with one.
export const STAGES = [["", "Found"], ["work", "In work"], ["ready", "Ready"]];
export const STATE = { new: ["dim", "Not exported"], changed: ["next", "Changed"], exported: ["done", "Exported"] };
// The board: what was found, what is worked on, what waits for an export, and what is out.
export const COLUMNS = [["found", "Found", "What Claude finds comes here."], ["work", "In work", "What you change comes here."], ["ready", "Ready", "Drag here what can go out."], ["out", "Out", "Exported ones come here."]];
export const columnOf = x => (x.state === "exported" ? "out" : x.item.stage ?? (x.state === "changed" || x.own ? "work" : "found"));
// The frames a video can be made in.
export const SIZES = [["1920x1080", "1920 by 1080"], ["1280x720", "1280 by 720"], ["3840x2160", "3840 by 2160"], ["1080x1920", "1080 by 1920"], ["1080x1080", "1080 by 1080"], ["1080x1350", "1080 by 1350"]];

// How captions look: a skin, how the word being said stands out, and where they sit.
export const LIGHTS = [["", "Like the rest"], ["colour", "Coloured"], ["box", "In a box"], ["pop", "Larger"], ["underline", "Underlined"], ["bounce", "Bounces"], ["sweep", "Filled as it is said"], ["slide", "A box that goes along"]];
// How captions say who speaks.
export const WHO = [["", "Not shown"], ["names", "By name"], ["colours", "By colour"]];
export const FACES = ["Segoe UI", "Arial", "Arial Black", "Bahnschrift", "Calibri", "Comic Sans MS", "Consolas", "Georgia", "Impact", "Nirmala UI", "Trebuchet MS", "Verdana"];
export const skinOf = it => (it.caption_skin === "words" ? "big" : it.caption_skin ?? "plain"); // "words" is the old name of big with a highlight
export const lightOf = it => it.caption_highlight ?? (it.caption_skin === "words" ? "colour" : "");

// The keys pressed.
export const KSKINS = [["boxed", "In a box"], ["plain", "Plain"], ["big", "Big"]];
export const CORNERS = ["top-left", "top", "top-right", "left", "middle", "right", "bottom-left", "bottom", "bottom-right"];
