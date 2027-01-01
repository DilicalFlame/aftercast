// What a saved picture is called, and the screens of this computer.
// A name Windows takes, and one that is not there yet: the moment is in it.
export const fileName = (of, now = new Date()) => {
  const two = n => String(n).padStart(2, "0");
  return `${of.replace(/[\\/:*?"<>|]+/g, " ").replace(/\s+/g, " ").trim() || "Picture"} ${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())} ${two(now.getHours())}.${two(now.getMinutes())}.${two(now.getSeconds())}.png`;
};
// OBS ends a name with the number of the screen: "BenQ(1)".
export const screenName = (s, i) => `${s.name.replace(/\(\d+\)$/, "").replace(/^\\\\\.\\DISPLAY\d+$/, "").trim() || "Screen " + (i + 1)}`;
