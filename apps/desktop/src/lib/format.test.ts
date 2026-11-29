import { describe, expect, it } from "vitest";
import { listDate, mailboxLabel, senderLabel } from "./format";

describe("listDate", () => {
  const now = new Date(2026, 10, 29, 15, 0);
  const at = (d: Date) => Math.floor(d.getTime() / 1000);

  it("shows only the time for today", () => {
    expect(listDate(at(new Date(2026, 10, 29, 9, 5)), now)).toMatch(/09.05|9.05/);
  });

  it("drops the year inside the current year", () => {
    expect(listDate(at(new Date(2026, 2, 12)), now)).not.toContain("2026");
  });

  it("keeps the year for older mail", () => {
    expect(listDate(at(new Date(2024, 2, 12)), now)).toContain("2024");
  });

  it("is empty without a date", () => {
    expect(listDate(null, now)).toBe("");
  });
});

describe("labels", () => {
  it("names the inbox in sentence case", () => {
    expect(mailboxLabel("INBOX")).toBe("Inbox");
    expect(mailboxLabel("Archive")).toBe("Archive");
  });

  it("falls back from name to address", () => {
    expect(senderLabel("  ", "sara@example.com")).toBe("sara@example.com");
    expect(senderLabel(null, null)).toBe("Unknown sender");
  });
});
