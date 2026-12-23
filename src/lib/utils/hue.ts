/** A colour of its own for a name: the same hue (0 to 359) every time, for art that has to be drawn. */
export const hueOf = (name: string) => [...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 17);
