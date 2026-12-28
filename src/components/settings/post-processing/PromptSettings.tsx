import React, { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ask } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { commands } from "@/bindings";
import {
  Dropdown,
  SettingContainer,
  SettingsGroup,
  Textarea,
} from "@/components/ui";
import { useSettings } from "@/hooks/useSettings";
import { Button } from "../../ui/Button";
import { Input } from "../../ui/Input";

const NEW_PROMPT = "__new__";

type CommandResult<T> =
  { status: "ok"; data: T } | { status: "error"; error: string };

const unwrap = async <T,>(command: Promise<CommandResult<T>>): Promise<T> => {
  const result = await command;
  if (result.status === "error") throw new Error(result.error);
  return result.data;
};

export const PromptSettings: React.FC = () => {
  const { t } = useTranslation();
  const { settings, refreshSettings } = useSettings();
  const prompts = settings?.post_process_prompts ?? [];
  const selectedPromptId = settings?.post_process_selected_prompt_id ?? null;
  const [editingPromptId, setEditingPromptId] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [text, setText] = useState("");

  const promptIds = prompts.map((prompt) => prompt.id).join("\n");
  const edited = prompts.find((prompt) => prompt.id === editingPromptId);

  const options = useMemo(
    () => [
      ...prompts.map((prompt) => ({ value: prompt.id, label: prompt.name })),
      {
        value: NEW_PROMPT,
        label: t("settings.postProcessing.prompts.createNew"),
      },
    ],
    [prompts, t],
  );

  useEffect(() => {
    const isKnown = prompts.some((prompt) => prompt.id === selectedPromptId);
    setEditingPromptId(isKnown ? selectedPromptId : (prompts[0]?.id ?? null));
  }, [promptIds, selectedPromptId]);

  // Depends on the saved values, not on the prompt object: any other setting
  // rebuilds that object, and the text being typed would be lost.
  useEffect(() => {
    setName(edited?.name ?? "");
    setText(edited?.prompt ?? "");
  }, [edited?.id, edited?.name, edited?.prompt]);

  const run = async (action: () => Promise<unknown>) => {
    try {
      await action();
      await refreshSettings();
    } catch (error) {
      console.error("Failed to change the prompts:", error);
      toast.error(t("settings.postProcessing.prompts.saveError"), {
        description: error instanceof Error ? error.message : String(error),
      });
    }
  };

  const handleSelect = (value: string) => {
    if (value === NEW_PROMPT) {
      setEditingPromptId(null);
      setName("");
      setText("");
      return;
    }
    setEditingPromptId(value);
    void run(() => unwrap(commands.setPostProcessSelectedPrompt(value)));
  };

  const handleSave = () =>
    run(async () => {
      const [savedName, savedText] = [name.trim(), text.trim()];
      if (editingPromptId) {
        await unwrap(
          commands.updatePostProcessPrompt(
            editingPromptId,
            savedName,
            savedText,
          ),
        );
        return;
      }
      const prompt = await unwrap(
        commands.addPostProcessPrompt(savedName, savedText),
      );
      await unwrap(commands.setPostProcessSelectedPrompt(prompt.id));
    });

  const handleDelete = async () => {
    if (!edited) return;
    const confirmed = await ask(
      t("settings.postProcessing.prompts.deleteConfirm", { name: edited.name }),
      {
        title: t("settings.postProcessing.prompts.deletePrompt"),
        kind: "warning",
      },
    );
    if (!confirmed) return;
    await run(() => unwrap(commands.deletePostProcessPrompt(edited.id)));
  };

  return (
    <SettingsGroup title={t("settings.postProcessing.prompts.title")}>
      <SettingContainer
        title={t("settings.postProcessing.prompts.selectedPrompt.title")}
        description={t(
          "settings.postProcessing.prompts.selectedPrompt.description",
        )}
        descriptionMode="tooltip"
        grouped={true}
        layout="stacked"
      >
        <div className="space-y-3">
          <Dropdown
            selectedValue={editingPromptId}
            options={options}
            onSelect={handleSelect}
            placeholder={t("settings.postProcessing.prompts.createNew")}
          />

          <Input
            className="w-full"
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            aria-label={t("settings.postProcessing.prompts.promptLabel")}
            placeholder={t(
              "settings.postProcessing.prompts.promptLabelPlaceholder",
            )}
            variant="compact"
          />

          <Textarea
            className="block w-full"
            value={text}
            onChange={(e) => setText(e.target.value)}
            aria-label={t("settings.postProcessing.prompts.promptInstructions")}
            placeholder={t(
              "settings.postProcessing.prompts.promptInstructionsPlaceholder",
            )}
          />

          <div className="flex gap-2">
            <Button
              onClick={() => void handleSave()}
              variant="primary"
              size="md"
              disabled={!name.trim() || !text.trim()}
            >
              {editingPromptId
                ? t("settings.postProcessing.prompts.updatePrompt")
                : t("settings.postProcessing.prompts.createPrompt")}
            </Button>
            {edited && (
              <Button
                onClick={() => void handleDelete()}
                variant="secondary"
                size="md"
              >
                {t("settings.postProcessing.prompts.deletePrompt")}
              </Button>
            )}
          </div>
        </div>
      </SettingContainer>
    </SettingsGroup>
  );
};
