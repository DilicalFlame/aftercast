// The shapes two sounds cross in, as the page draws and plays them.
export const CURVES = { even: "As loud all the way", straight: "Straight", soft: "Soft at both ends", quick: "Most of it at once", none: "Both in full" };
// As `afade` has them: qsin, tri, hsin and cbr.
export const curve = (shape = "even", x) => ({ even: Math.sin((x * Math.PI) / 2), straight: x, soft: (1 - Math.cos(x * Math.PI)) / 2, quick: Math.cbrt(x), none: 1 })[shape];
