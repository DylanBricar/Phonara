import React, { useState, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { check, type DownloadEvent } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { arch, platform } from "@tauri-apps/plugin-os";
import { ProgressBar } from "../shared";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { useSettings } from "../../hooks/useSettings";
import { commands } from "../../bindings";
import {
  resolvePortableInstallerUrl,
  PORTABLE_RELEASES_URL,
} from "./portableInstaller";

interface UpdateCheckerProps {
  className?: string;
}

type UpdatePhase =
  | "idle"
  | "checking"
  | "downloading"
  | "installing"
  | "restarting"
  | "restart-ready";

const getErrorMessage = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

const closeUpdate = async (update: { close: () => Promise<void> }) => {
  try {
    await update.close();
  } catch (error) {
    console.error("Failed to close update resource:", error);
  }
};

const UpdateChecker: React.FC<UpdateCheckerProps> = ({ className = "" }) => {
  const { t } = useTranslation();
  const [updatePhase, setPhase] = useState<UpdatePhase>("idle");
  // The tray event listener outlives a render: it needs the current phase, or
  // it would start a check in the middle of an installation.
  const updatePhaseRef = useRef<UpdatePhase>("idle");
  const setUpdatePhase = (phase: UpdatePhase) => {
    updatePhaseRef.current = phase;
    setPhase(phase);
  };
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const [downloadProgress, setDownloadProgress] = useState(0);
  const [showUpToDate, setShowUpToDate] = useState(false);
  const [showPortableUpdateDialog, setShowPortableUpdateDialog] =
    useState(false);
  const [portableInstallerUrl, setPortableInstallerUrl] = useState<string>(
    PORTABLE_RELEASES_URL,
  );

  const { settings, isLoading, updateChecksLocked } = useSettings();
  // Wait for the lock state too (null = not loaded yet), otherwise the first
  // render could fire an update check before PHONARA_DISABLE_UPDATER is known.
  const settingsLoaded =
    !isLoading && settings !== null && updateChecksLocked !== null;
  // Forced-off by system configuration (PHONARA_DISABLE_UPDATER) overrides the
  // stored preference without persisting it, mirroring the backend's effective
  // updater state.
  const updateChecksEnabled =
    (settings?.update_checks_enabled ?? false) && updateChecksLocked === false;

  const upToDateTimeoutRef = useRef<ReturnType<typeof setTimeout> | undefined>(
    undefined,
  );
  const isManualCheckRef = useRef(false);
  const downloadedBytesRef = useRef(0);
  const contentLengthRef = useRef(0);

  const isChecking = updatePhase === "checking";
  const isUpdating =
    updatePhase === "downloading" ||
    updatePhase === "installing" ||
    updatePhase === "restarting";

  useEffect(() => {
    if (!settingsLoaded) return;

    if (!updateChecksEnabled) {
      if (upToDateTimeoutRef.current) {
        clearTimeout(upToDateTimeoutRef.current);
      }
      setUpdatePhase("idle");
      setUpdateAvailable(false);
      setShowUpToDate(false);
      return;
    }

    checkForUpdates();

    const updateUnlisten = listen("check-for-updates", () => {
      handleManualUpdateCheck();
    });

    return () => {
      if (upToDateTimeoutRef.current) {
        clearTimeout(upToDateTimeoutRef.current);
      }
      updateUnlisten.then((fn) => fn());
    };
  }, [settingsLoaded, updateChecksEnabled]);

  const checkForUpdates = async () => {
    if (!updateChecksEnabled || updatePhaseRef.current !== "idle") return;

    try {
      setUpdatePhase("checking");
      const update = await check();

      if (update) {
        setUpdateAvailable(true);
        setShowUpToDate(false);
        // Portable installs can't self-update in place — the manual dialog links
        // straight at the matching installer from this manifest instead.
        setPortableInstallerUrl(
          resolvePortableInstallerUrl(update.rawJson, platform(), arch()),
        );
      } else {
        setUpdateAvailable(false);

        if (isManualCheckRef.current) {
          setShowUpToDate(true);
          if (upToDateTimeoutRef.current) {
            clearTimeout(upToDateTimeoutRef.current);
          }
          upToDateTimeoutRef.current = setTimeout(() => {
            setShowUpToDate(false);
          }, 3000);
        }
      }
    } catch (error) {
      console.error("Failed to check for updates:", error);
      toast.error(t("footer.updateCheckFailed"), {
        description: getErrorMessage(error),
      });
    } finally {
      setUpdatePhase("idle");
      isManualCheckRef.current = false;
    }
  };

  const handleManualUpdateCheck = () => {
    if (!updateChecksEnabled) return;
    isManualCheckRef.current = true;
    checkForUpdates();
  };

  const resetInstallState = () => {
    setDownloadProgress(0);
    downloadedBytesRef.current = 0;
    contentLengthRef.current = 0;
  };

  const handleDownloadEvent = (event: DownloadEvent) => {
    switch (event.event) {
      case "Started":
        setUpdatePhase("downloading");
        downloadedBytesRef.current = 0;
        contentLengthRef.current = event.data.contentLength ?? 0;
        setDownloadProgress(0);
        break;
      case "Progress": {
        downloadedBytesRef.current += event.data.chunkLength;
        const progress =
          contentLengthRef.current > 0
            ? Math.round(
                (downloadedBytesRef.current / contentLengthRef.current) * 100,
              )
            : 0;
        setDownloadProgress(Math.min(progress, 99));
        break;
      }
      case "Finished":
        setDownloadProgress(100);
        setUpdatePhase("installing");
        break;
    }
  };

  const restartApp = async () => {
    try {
      setUpdatePhase("restarting");
      await relaunch();
      setUpdatePhase("restart-ready");
    } catch (error) {
      console.error("Failed to restart after update:", error);
      setUpdatePhase("restart-ready");
      toast.error(t("footer.restartFailed"), {
        description: getErrorMessage(error),
      });
    }
  };

  const installUpdate = async () => {
    if (!updateChecksEnabled) return;

    try {
      const portable = await commands.isPortable();
      if (portable) {
        setShowPortableUpdateDialog(true);
        return;
      }

      setUpdatePhase("checking");
      resetInstallState();
      const update = await check();

      if (!update) {
        setUpdateAvailable(false);
        setShowUpToDate(true);
        setUpdatePhase("idle");
        return;
      }

      try {
        await update.download(handleDownloadEvent);
        setUpdatePhase("installing");
        await update.install();
      } finally {
        await closeUpdate(update);
      }

      setUpdateAvailable(false);
      await restartApp();
    } catch (error) {
      console.error("Failed to install update:", error);
      setUpdatePhase("idle");
      resetInstallState();
      toast.error(t("footer.updateInstallFailed"), {
        description: getErrorMessage(error),
      });
    }
  };

  const getUpdateStatusText = () => {
    if (!updateChecksEnabled) {
      return t("footer.updateCheckingDisabled");
    }
    if (updatePhase === "downloading") {
      return downloadProgress > 0
        ? t("footer.downloading", {
            progress: downloadProgress.toString().padStart(3),
          })
        : t("footer.preparing");
    }
    if (updatePhase === "installing") return t("footer.installing");
    if (updatePhase === "restarting") return t("footer.restart");
    if (updatePhase === "restart-ready") return t("footer.restart");
    if (isChecking) return t("footer.checkingUpdates");
    if (showUpToDate) return t("footer.upToDate");
    if (updateAvailable) return t("footer.updateAvailableShort");
    return t("footer.checkForUpdates");
  };

  const getUpdateStatusAction = () => {
    if (!updateChecksEnabled) return undefined;
    if (updatePhase === "restart-ready") return restartApp;
    if (updateAvailable && !isUpdating) return installUpdate;
    if (!isChecking && !isUpdating && !updateAvailable)
      return handleManualUpdateCheck;
    return undefined;
  };

  const isUpdateDisabled = !updateChecksEnabled || isChecking || isUpdating;
  const isUpdateClickable =
    (!isUpdateDisabled &&
      (updateAvailable || (!isChecking && !showUpToDate))) ||
    updatePhase === "restart-ready";

  // When no installer could be resolved for this target the button falls back to
  // the releases index, so the dialog has to say "browse" rather than "download".
  const hasDirectInstaller = portableInstallerUrl !== PORTABLE_RELEASES_URL;

  return (
    <>
      <Dialog
        open={showPortableUpdateDialog}
        onOpenChange={setShowPortableUpdateDialog}
        title={t("footer.portableUpdateTitle")}
        closeLabel={t("common.close")}
        footer={
          <Button
            onClick={() => {
              void openUrl(portableInstallerUrl);
              setShowPortableUpdateDialog(false);
            }}
          >
            {hasDirectInstaller
              ? t("footer.portableUpdateButton")
              : t("footer.portableUpdateBrowseButton")}
          </Button>
        }
      >
        <p className="text-sm text-text/80">
          {hasDirectInstaller
            ? t("footer.portableUpdateMessage")
            : t("footer.portableUpdateBrowseMessage")}
        </p>
      </Dialog>
      <div className={`flex items-center gap-3 ${className}`}>
        {isUpdateClickable ? (
          <button
            onClick={getUpdateStatusAction()}
            disabled={isUpdateDisabled}
            className={`transition-colors disabled:opacity-50 tabular-nums ${
              updateAvailable
                ? "text-accent-text font-medium"
                : "text-text/60 hover:text-text/80"
            }`}
          >
            {getUpdateStatusText()}
          </button>
        ) : (
          <span className="text-text/60 tabular-nums">
            {getUpdateStatusText()}
          </span>
        )}

        {updatePhase === "downloading" && downloadProgress > 0 && (
          <ProgressBar
            progress={[
              {
                id: "update",
                percentage: downloadProgress,
              },
            ]}
            size="large"
          />
        )}
      </div>
    </>
  );
};

export default UpdateChecker;
