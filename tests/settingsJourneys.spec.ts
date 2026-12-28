import { expect, test, type Page } from "@playwright/test";
import { callsTo, mockTauri } from "./fixtures/tauriMock";

test.setTimeout(60_000);

const openTab = async (page: Page, name: string) => {
  await page.getByRole("tab", { name, exact: true }).click();
};

const transcribeShortcut = (page: Page) =>
  page.getByRole("button", { name: /^Transcribe Shortcut:/ });

test.describe("shortcut field", () => {
  test("records with the keyboard only and saves the combination", async ({
    page,
  }) => {
    await mockTauri(page, {
      answers: {
        change_binding: { success: true, binding: null, error: null },
      },
    });
    await page.goto("/");
    await transcribeShortcut(page).focus();
    await page.keyboard.press("Enter");
    await expect(transcribeShortcut(page)).toHaveAttribute(
      "data-keyboard-capture",
      "true",
    );
    await page.keyboard.press("Control+k");

    await expect
      .poll(() => callsTo(page, "change_binding"))
      .toEqual([
        {
          command: "change_binding",
          args: { id: "transcribe", binding: "ctrl+k" },
        },
      ]);
    await expect
      .poll(async () => (await callsTo(page, "resume_all_bindings")).length)
      .toBeGreaterThan(0);
    await expect(transcribeShortcut(page)).not.toHaveAttribute(
      "data-keyboard-capture",
      "true",
    );
  });

  for (const [way, leave] of [
    ["Escape", (page: Page) => page.keyboard.press("Escape")],
    ["a click elsewhere", (page: Page) => page.mouse.click(5, 5)],
    ["another tab", (page: Page) => openTab(page, "History")],
  ] as const) {
    test(`gives the shortcuts back after ${way}`, async ({ page }) => {
      await mockTauri(page);
      await page.goto("/");
      await transcribeShortcut(page).click();
      await expect
        .poll(async () => (await callsTo(page, "suspend_all_bindings")).length)
        .toBe(1);
      await expect(transcribeShortcut(page)).toHaveAttribute(
        "data-keyboard-capture",
        "true",
      );
      await leave(page);
      await expect
        .poll(async () => (await callsTo(page, "resume_all_bindings")).length)
        .toBe(1);
      expect(await callsTo(page, "change_binding")).toEqual([]);
    });
  }

  test("moves the capture from one field to the next", async ({ page }) => {
    await mockTauri(page);
    await page.goto("/");
    await transcribeShortcut(page).click();
    await expect(transcribeShortcut(page)).toHaveAttribute(
      "data-keyboard-capture",
      "true",
    );
    const next = page.getByRole("button", { name: /^Show History:/ });
    await next.click();
    await expect(next).toHaveAttribute("data-keyboard-capture", "true");

    // Resuming after the second suspension would let the keys act for real.
    const order = await page.evaluate(() =>
      window.tauriMock.calls
        .map((call) => call.command)
        .filter((name) => /^(suspend|resume)_all_bindings$/.test(name)),
    );
    expect(order).toEqual([
      "suspend_all_bindings",
      "resume_all_bindings",
      "suspend_all_bindings",
    ]);
    await expect(transcribeShortcut(page)).not.toHaveAttribute(
      "data-keyboard-capture",
      "true",
    );
  });

  test("shows an empty shortcut again when its new keys are refused", async ({
    page,
  }) => {
    await mockTauri(page, { failures: { change_binding: "shortcut-in-use" } });
    await page.goto("/");
    const field = page.getByRole("button", { name: /^Show History:/ });
    const emptyName = await field.getAttribute("aria-label");
    const emptyText = await field.textContent();
    await field.click();
    await expect(field).toHaveAttribute("data-keyboard-capture", "true");
    await page.keyboard.press("F6");
    await expect(
      page.getByText("This shortcut is already used for another action."),
    ).toBeVisible();
    await expect(field).toHaveText(emptyText ?? "");
    expect(await field.getAttribute("aria-label")).toBe(emptyName);
  });

  test("says when another action already uses the keys", async ({ page }) => {
    await mockTauri(page, {
      answers: {
        change_binding: {
          success: false,
          binding: null,
          error: "shortcut-in-use",
        },
      },
    });
    await page.goto("/");
    await transcribeShortcut(page).click();
    await expect(transcribeShortcut(page)).toHaveAttribute(
      "data-keyboard-capture",
      "true",
    );
    await page.keyboard.press("F6");
    await expect(
      page.getByText("This shortcut is already used for another action."),
    ).toBeVisible();
  });
});

const historyEntry = {
  id: 1,
  file_name: "1.wav",
  timestamp: 1_760_000_000,
  saved: false,
  title: "",
  transcription_text: "Dictation 1",
  post_processed_text: null,
  post_process_prompt: null,
  post_process_requested: false,
};

test.describe("history", () => {
  test("asks before deleting a dictation", async ({ page }) => {
    await mockTauri(page, {
      answers: {
        get_history_entries: { entries: [historyEntry], has_more: false },
        "plugin:dialog|message": "No",
      },
    });
    await page.goto("/");
    await openTab(page, "History");
    await page.getByRole("button", { name: "Delete entry" }).click();
    await expect
      .poll(async () => (await callsTo(page, "plugin:dialog|message")).length)
      .toBe(1);
    expect(await callsTo(page, "delete_history_entry")).toEqual([]);
    await expect(page.getByText("Dictation 1")).toBeVisible();
  });

  test("tells a failed load from an empty history", async ({ page }) => {
    await mockTauri(page, {
      failures: { get_history_entries: "database is locked" },
      answers: {
        get_history_entries: { entries: [historyEntry], has_more: false },
      },
    });
    await page.goto("/");
    await openTab(page, "History");
    await expect(page.getByRole("alert")).toContainText(
      "The history could not be loaded.",
    );
    await expect(page.getByText(/No transcriptions yet/)).toHaveCount(0);
    await page.evaluate(() => {
      window.tauriMock.failures = {};
    });
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByText("Dictation 1")).toBeVisible();
  });

  test("saves a lower limit once, after a confirmation", async ({ page }) => {
    await mockTauri(page, {
      settings: {
        history_limit: 500,
        recording_retention_period: "preserve_limit",
      },
    });
    await page.goto("/");
    await openTab(page, "Advanced");
    const limit = page.getByRole("spinbutton", { name: "History Limit" });
    await limit.click();
    await limit.press("ControlOrMeta+a");
    await limit.pressSequentially("100");
    expect(await callsTo(page, "update_history_limit")).toEqual([]);
    await limit.press("Enter");
    await expect
      .poll(() => callsTo(page, "update_history_limit"))
      .toEqual([{ command: "update_history_limit", args: { limit: 100 } }]);
    expect(await callsTo(page, "plugin:dialog|message")).toHaveLength(1);
  });
});

test("post-processing can be turned on from the advanced settings", async ({
  page,
}) => {
  await mockTauri(page);
  await page.goto("/");
  await expect(page.getByRole("tab", { name: "Post Process" })).toHaveCount(0);
  await openTab(page, "Advanced");
  await page
    .getByText("Post Processing", { exact: true })
    .scrollIntoViewIfNeeded();
  await page
    .getByRole("checkbox", { name: "Post Processing", exact: true })
    .click({ force: true });
  await expect
    .poll(() => callsTo(page, "change_post_process_enabled_setting"))
    .toHaveLength(1);
  await expect(page.getByRole("tab", { name: "Post Process" })).toHaveCount(1);
});

test("a refused setting is announced", async ({ page }) => {
  await mockTauri(page, {
    failures: { change_mute_while_recording_setting: "disk full" },
  });
  await page.goto("/");
  await page
    .getByRole("checkbox", { name: "Mute While Recording" })
    .click({ force: true });
  await expect(
    page.getByText(
      "This setting could not be saved. The previous value is back.",
    ),
  ).toBeVisible();
});

test("a prompt being typed survives a change of another setting", async ({
  page,
}) => {
  await mockTauri(page, {
    settings: {
      post_process_enabled: true,
      post_process_provider_id: "custom",
      post_process_providers: [
        {
          id: "custom",
          label: "Custom",
          base_url: "http://localhost:9",
          allow_base_url_edit: true,
          requires_api_key: true,
        },
      ],
      post_process_prompts: [{ id: "p1", name: "Fix", prompt: "Fix this" }],
      post_process_selected_prompt_id: "p1",
    },
  });
  await page.goto("/");
  await openTab(page, "Post Process");
  const text = page.getByRole("textbox", { name: "Prompt Instructions" });
  await text.fill("A long draft");
  const url = page.getByRole("textbox", { name: "Base URL" });
  await url.fill("http://localhost:10");
  await url.blur();
  await expect
    .poll(
      async () =>
        (await callsTo(page, "change_post_process_base_url_setting")).length,
    )
    .toBe(1);
  await expect(text).toHaveValue("A long draft");
});

test("a dropdown works with the arrow keys", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  const trigger = page.getByRole("button", { name: /^Sound Theme/ });
  await trigger.focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("option", { name: "Marimba" })).toBeFocused();
  await page.keyboard.press("End");
  await expect(page.getByRole("option").last()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();
});

test("the sidebar works with the arrow keys", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  await page.getByRole("tab", { name: "General" }).focus();
  await page.keyboard.press("ArrowDown");
  const history = page.getByRole("tab", { name: "History" });
  await expect(history).toBeFocused();
  await expect(history).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(page.getByRole("tab", { name: "About" })).toBeFocused();
});

test("a button shows where the keyboard focus is", async ({ page }) => {
  await mockTauri(page);
  await page.goto("/");
  const button = page.getByRole("button", { name: "Choose Audio File" });
  const shadow = () =>
    button.evaluate((element) => getComputedStyle(element).boxShadow);
  const atRest = await shadow();
  await page.getByRole("tab", { name: "General", exact: true }).focus();
  for (let step = 0; step < 40; step += 1) {
    await page.keyboard.press("Tab");
    if (await button.evaluate((el) => el === document.activeElement)) break;
  }
  await expect(button).toBeFocused();
  await expect.poll(shadow).not.toBe(atRest);
});
