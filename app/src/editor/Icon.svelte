<script module>
  // Line icons on a 24 by 24 grid, drawn in the colour of the text round them.
  export const PATHS = {
    layers: "M12 3 2 8.5 12 14l10-5.5ZM2 13l10 5.5L22 13M2 17.5 12 23l10-5.5",
    videos: "M4 5h16v14H4zM8 5v14M16 5v14M4 9h4M4 15h4M16 9h4M16 15h4",
    text: "M5 6V4h14v2M12 4v16M9 20h6",
    shapes: "M7 4l4 7H3zM13 13h8v8h-8zM7 13a4 4 0 100 8 4 4 0 100-8z",
    stickers: "M12 3a9 9 0 109 9c-5 1-10-4-9-9zM12 3l9 9M8 13h.01M9 16q3 2 5 0",
    overlays: "M12 3l9 5-9 5-9-5zM3 13l9 5 9-5M3 17l9 5 9-5",
    media: "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15 8h.01",
    library: "M6 3h12v18l-6-4-6 4z",
    filter: "M4 5h16l-6 7v7l-4-2v-5z",
    clip: "M4 7h10M18 7h2M4 17h2M10 17h10M16 4v6M8 14v6",
    video: "M3 8h18v12H3zM3 8l3-4h4L7 8M13 4l-3 4M17 4h4l-1 4",
    captions: "M3 5h18v14H3zM10 10a3 3 0 100 4M17 10a3 3 0 100 4",
    keys: "M3 7h18v11H3zM7 11h.01M11 11h.01M15 11h.01M8 15h8",
    upright: "M7 3h10v18H7zM11 18h2",
    details: "M12 3a9 9 0 100 18 9 9 0 100-18zM12 11v6M12 7h.01",
    chat: "M4 5h16v11H9l-5 4z",
    replace: "M4 9a8 8 0 0114-4l2 2M20 3v4h-4M20 15a8 8 0 01-14 4l-2-2M4 21v-4h4",
    transition: "M4 5l8 7-8 7zM20 5l-8 7 8 7z",
    split: "M6 4a2 2 0 100 4 2 2 0 100-4zM6 16a2 2 0 100 4 2 2 0 100-4zM8 8l12 10M8 16L20 6",
    duplicate: "M9 9h11v11H9zM5 15H4V4h11v1",
    star: "M12 4l2.5 5 5.5.8-4 3.9 1 5.5-5-2.6-5 2.6 1-5.5-4-3.9 5.5-.8z",
    trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
    reverse: "M11 6l-7 6 7 6zM20 6l-7 6 7 6z",
    play: "M6 4l14 8-14 8z",
    pause: "M7 4v16M17 4v16",
    start: "M5 4v16M19 5L9 12l10 7z",
    end: "M19 4v16M5 5l10 7-10 7z",
    back: "M8 6l-5 6 5 6M14 6v12",
    forward: "M16 6l5 6-5 6M10 6v12",
    loop: "M4 11V8a3 3 0 013-3h11M15 2l3 3-3 3M20 13v3a3 3 0 01-3 3H6M9 22l-3-3 3-3",
    next: "M5 12h14M13 6l6 6-6 6",
  };
</script>

<script>
  let { name, size = 18, fill = false } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill={fill ? "currentColor" : "none"} stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={PATHS[name]} /></svg>
