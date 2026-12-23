import { describe, expect, it } from "vitest";
import { duration, formatBytes, formatDate, plural, timeAgo } from "./format";

describe("formatBytes", () => {
  it("picks the unit that reads best", () => {
    expect([0, 1, 12_400, 4_200_000, 640_000_000, 4_250_000_000, 2e12].map(formatBytes)).toEqual(["0 KB", "1 KB", "12 KB", "4.2 MB", "640 MB", "4.3 GB", "2 TB"]);
  });
});

describe("timeAgo", () => {
  const ago = (mins: number) => timeAgo(Math.floor(Date.now() / 1000) - mins * 60);
  it("goes from minutes to days, then says the date", () => {
    expect([0, 5, 61, 60 * 24, 60 * 24 * 3].map(ago)).toEqual(["just now", "5 min ago", "1 h ago", "1 day ago", "3 days ago"]);
    const old = "2020-03-07T12:00:00Z";
    expect(timeAgo(old)).toBe(formatDate(old));
  });
  it("reads disk timestamps like server timestamps", () => {
    const seconds = Math.floor(Date.now() / 1000) - 120;
    expect(timeAgo(String(seconds))).toBe(timeAgo(seconds));
    expect(timeAgo(new Date(seconds * 1000).toISOString())).toBe(timeAgo(seconds));
  });
});

it("counts, and says how long", () => {
  expect([plural(1, "game"), plural(0, "game")]).toEqual(["1 game", "0 games"]);
  expect([null, 0.2, 59, 720, 3900].map(duration)).toEqual(["—", "1 s", "59 s", "12 min", "1 h 5 min"]);
  expect(formatDate(null)).toBe("");
});
