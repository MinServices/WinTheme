"use client";

import React, { useCallback, useEffect, useMemo, useState } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { Icon } from "@iconify/react";
import {
  Badge,
  Button,
  ComboBox,
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
  Input,
  Modal,
  Switch,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@min98/ui";
import { toast } from "sonner";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import {
  HookExclusionFormValues,
  createHookExclusionSchema,
} from "@/schemas/settings.schema";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import {
  ExclusionMatchKind,
  HookExclusionRuleDto,
  RunningAppCandidateDto,
} from "@/types/wintheme";
import { parseError } from "@/utils/systemUtil";

interface HookExclusionsModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export const HookExclusionsModal: React.FC<HookExclusionsModalProps> = ({
  open,
  onOpenChange,
}) => {
  const { t } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const upsertHookExclusion = useWinThemeStore((s) => s.upsertHookExclusion);
  const toggleHookExclusion = useWinThemeStore((s) => s.toggleHookExclusion);
  const deleteHookExclusion = useWinThemeStore((s) => s.deleteHookExclusion);

  const [activeTab, setActiveTab] = useState("running");
  const [searchQuery, setSearchQuery] = useState("");
  const [candidates, setCandidates] = useState<RunningAppCandidateDto[]>([]);
  const [loadingCandidates, setLoadingCandidates] = useState(false);

  const exclusions = useMemo(
    () => snapshot?.hookExclusions ?? [],
    [snapshot?.hookExclusions]
  );

  const schema = useMemo(() => createHookExclusionSchema(t), [t]);
  const form = useForm<HookExclusionFormValues>({
    resolver: zodResolver(schema),
    defaultValues: {
      matchKind: "process_name",
      pattern: "",
      displayName: "",
      reason: "",
      enabled: true,
    },
  });

  const refreshRunningApps = useCallback(async () => {
    setLoadingCandidates(true);
    try {
      const list = await winThemeBridge.listRunningHookCandidates();
      setCandidates(list);
    } catch (err) {
      toast.error(parseError(err));
    } finally {
      setLoadingCandidates(false);
    }
  }, []);

  useEffect(() => {
    if (open) {
      void refreshRunningApps();
    }
  }, [open, refreshRunningApps]);

  const queryLower = searchQuery.trim().toLowerCase();

  const filteredCandidates = useMemo(() => {
    if (!queryLower) return candidates;
    return candidates.filter(
      (item) =>
        item.exeName.toLowerCase().includes(queryLower) ||
        item.windowTitle.toLowerCase().includes(queryLower) ||
        item.windowClass.toLowerCase().includes(queryLower)
    );
  }, [candidates, queryLower]);

  const filteredRules = useMemo(() => {
    if (!queryLower) return exclusions;
    return exclusions.filter(
      (rule) =>
        rule.pattern.toLowerCase().includes(queryLower) ||
        rule.displayName.toLowerCase().includes(queryLower) ||
        rule.reason.toLowerCase().includes(queryLower)
    );
  }, [exclusions, queryLower]);

  const handleQuickExcludeApp = async (item: RunningAppCandidateDto) => {
    try {
      await upsertHookExclusion({
        matchKind: "process_name",
        pattern: item.exeName,
        displayName: item.windowTitle || item.exeName,
        reason: `Excluded from running apps (${item.exeName})`,
        enabled: true,
      });
      toast.success(t("shell.exclusionSavedToast", { name: item.exeName }));
      await refreshRunningApps();
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleToggleRule = async (rule: HookExclusionRuleDto, nextEnabled: boolean) => {
    try {
      await toggleHookExclusion(rule.id, nextEnabled);
      await refreshRunningApps();
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleTogglePresetGroup = async (group: string, enable: boolean) => {
    const targets = exclusions.filter(
      (r) => r.isPreset && r.presetGroup === group && r.enabled !== enable
    );
    for (const rule of targets) {
      try {
        await toggleHookExclusion(rule.id, enable);
      } catch (err) {
        toast.error(parseError(err));
        break;
      }
    }
    await refreshRunningApps();
  };

  const handleDeleteRule = async (rule: HookExclusionRuleDto) => {
    try {
      await deleteHookExclusion(rule.id);
      toast.success(t("shell.exclusionRemovedToast", { name: rule.pattern }));
      await refreshRunningApps();
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleBrowseExe = async () => {
    try {
      const picked = await winThemeBridge.pickExecutableFile();
      if (!picked) return;
      const currentKind = form.getValues("matchKind");
      const fileName = picked.split(/[\\/]/).pop() ?? picked;
      if (currentKind === "process_name") {
        form.setValue("pattern", fileName, { shouldValidate: true });
      } else {
        form.setValue("matchKind", "exact_path", { shouldValidate: true });
        form.setValue("pattern", picked, { shouldValidate: true });
      }
      if (!form.getValues("displayName").trim()) {
        form.setValue("displayName", fileName.replace(/\.exe$/i, ""));
      }
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleAddRule = async (values: HookExclusionFormValues) => {
    try {
      await upsertHookExclusion({
        matchKind: values.matchKind,
        pattern: values.pattern,
        displayName: values.displayName,
        reason: values.reason,
        enabled: values.enabled,
      });
      toast.success(
        t("shell.exclusionSavedToast", {
          name: values.displayName || values.pattern,
        })
      );
      form.reset({
        matchKind: "process_name",
        pattern: "",
        displayName: "",
        reason: "",
        enabled: true,
      });
      setActiveTab("rules");
      await refreshRunningApps();
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const kindOptions: Array<{ value: ExclusionMatchKind; label: string }> = [
    { value: "process_name", label: t("shell.kindProcessName") },
    { value: "exact_path", label: t("shell.kindExactPath") },
    { value: "folder_prefix", label: t("shell.kindFolderPrefix") },
    { value: "window_class", label: t("shell.kindWindowClass") },
  ];

  const kindLabel = (kind: ExclusionMatchKind) =>
    kindOptions.find((o) => o.value === kind)?.label ?? kind;

  const isGroupAllEnabled = (group: string) => {
    const items = exclusions.filter((r) => r.isPreset && r.presetGroup === group);
    return items.length > 0 && items.every((r) => r.enabled);
  };

  const protectionBadge = (item: RunningAppCandidateDto) => {
    switch (item.protection) {
      case "excluded_by_user":
        return <Badge variant="secondary">{t("shell.protExcludedUser")}</Badge>;
      case "protected_core_or_game":
        return <Badge variant="outline">{t("shell.protProtectedCore")}</Badge>;
      case "protected_admin":
        return <Badge variant="outline">{t("shell.protProtectedAdmin")}</Badge>;
      default:
        return <Badge>{t("shell.protEligible")}</Badge>;
    }
  };

  return (
    <Modal
      open={open}
      onOpenChange={onOpenChange}
      size="2xl"
      title={t("shell.exclusionsModalTitle")}
      description={t("shell.exclusionsModalDesc")}
    >
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-[220px] flex-1">
            <Input
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t("shell.searchPlaceholder")}
              className="pl-8"
            />
            <Icon
              icon="lucide:search"
              className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
            />
          </div>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={loadingCandidates || busy}
            onClick={() => void refreshRunningApps()}
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon icon="lucide:refresh-cw" className="size-3.5" />
            <span>{t("shell.refreshAppsBtn")}</span>
          </Button>
        </div>

        <Tabs value={activeTab} onValueChange={setActiveTab}>
          <TabsList className="w-full">
            <TabsTrigger value="running" className="flex-1 gap-1.5 text-xs">
              <Icon icon="lucide:app-window" className="size-3.5" />
              <span>{t("shell.tabRunningApps")}</span>
            </TabsTrigger>
            <TabsTrigger value="rules" className="flex-1 gap-1.5 text-xs">
              <Icon icon="lucide:ban" className="size-3.5" />
              <span>
                {t("shell.tabRules")} ({exclusions.filter((r) => r.enabled).length})
              </span>
            </TabsTrigger>
            <TabsTrigger value="add" className="flex-1 gap-1.5 text-xs">
              <Icon icon="lucide:plus" className="size-3.5" />
              <span>{t("shell.tabAddRule")}</span>
            </TabsTrigger>
          </TabsList>

          <TabsContent value="running" className="mt-3 max-h-[360px] space-y-2 overflow-y-auto pr-1">
            {filteredCandidates.length === 0 ? (
              <p className="rounded-xl border border-dashed border-border/70 p-6 text-center text-xs text-muted-foreground">
                {t("shell.noRunningApps")}
              </p>
            ) : (
              filteredCandidates.map((item) => (
                <div
                  key={`${item.pid}-${item.exeName}`}
                  className="wintheme-glass-subcard flex flex-wrap items-center justify-between gap-2 rounded-xl border border-border/75 bg-background/85 p-3 dark:bg-background/60"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-xs font-semibold text-foreground">
                        {item.windowTitle}
                      </span>
                      <span className="rounded bg-muted px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground">
                        {item.exeName}
                      </span>
                      {protectionBadge(item)}
                    </div>
                    <p className="mt-0.5 truncate font-mono text-[11px] text-muted-foreground">
                      {item.exePath || item.windowClass}
                    </p>
                  </div>

                  {item.protection === "eligible" && (
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      disabled={busy}
                      onClick={() => void handleQuickExcludeApp(item)}
                      className="gap-1.5 rounded-xl text-xs"
                    >
                      <Icon icon="lucide:ban" className="size-3.5" />
                      <span>{t("shell.excludeActionBtn")}</span>
                    </Button>
                  )}

                  {item.protection === "excluded_by_user" && item.matchedRuleId && (
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      onClick={() =>
                        void toggleHookExclusion(item.matchedRuleId!, false).then(() =>
                          refreshRunningApps()
                        )
                      }
                      className="gap-1.5 rounded-xl text-xs"
                    >
                      <span>{t("shell.unexcludeActionBtn")}</span>
                    </Button>
                  )}
                </div>
              ))
            )}
          </TabsContent>

          <TabsContent value="rules" className="mt-3 space-y-3">
            <div className="wintheme-glass-subcard flex flex-wrap items-center gap-2 rounded-xl border border-border/75 bg-background/85 p-2.5 dark:bg-background/50">
              <span className="text-[11px] font-medium text-muted-foreground">
                {t("shell.presetQuickHeading")}:
              </span>
              {[
                { key: "games", label: t("shell.presetGroupGames") },
                { key: "browsers", label: t("shell.presetGroupBrowsers") },
                { key: "creative", label: t("shell.presetGroupCreative") },
                { key: "security", label: t("shell.presetGroupSecurity") },
              ].map((grp) => {
                const active = isGroupAllEnabled(grp.key);
                return (
                  <Button
                    key={grp.key}
                    type="button"
                    size="sm"
                    variant={active ? "default" : "outline"}
                    disabled={busy}
                    onClick={() => void handleTogglePresetGroup(grp.key, !active)}
                    className="h-7 rounded-lg px-2.5 text-[11px]"
                  >
                    {grp.label}
                  </Button>
                );
              })}
            </div>

            <div className="max-h-[300px] space-y-2 overflow-y-auto pr-1">
              {filteredRules.length === 0 ? (
                <p className="rounded-xl border border-dashed border-border/70 p-6 text-center text-xs text-muted-foreground">
                  {t("shell.noRulesMatch")}
                </p>
              ) : (
                filteredRules.map((rule) => (
                  <div
                    key={rule.id}
                    className="wintheme-glass-subcard flex items-center justify-between gap-3 rounded-xl border border-border/75 bg-background/85 p-3 dark:bg-background/60"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-xs font-semibold text-foreground">
                          {rule.displayName || rule.pattern}
                        </span>
                        <Badge variant="outline" className="text-[10px]">
                          {kindLabel(rule.matchKind)}
                        </Badge>
                        {rule.isPreset && (
                          <Badge variant="secondary" className="text-[10px]">
                            Preset
                          </Badge>
                        )}
                      </div>
                      <p className="mt-0.5 truncate font-mono text-[11px] text-muted-foreground">
                        {rule.pattern}
                        {rule.reason ? ` · ${rule.reason}` : ""}
                      </p>
                    </div>

                    <div className="flex items-center gap-2">
                      <Switch
                        checked={rule.enabled}
                        disabled={busy}
                        onCheckedChange={(checked) => void handleToggleRule(rule, checked)}
                      />
                      {!rule.isPreset && (
                        <Button
                          type="button"
                          size="sm"
                          variant="ghost"
                          disabled={busy}
                          onClick={() => void handleDeleteRule(rule)}
                          className="size-8 p-0 text-destructive"
                        >
                          <Icon icon="lucide:trash" className="size-3.5" />
                        </Button>
                      )}
                    </div>
                  </div>
                ))
              )}
            </div>
          </TabsContent>

          <TabsContent value="add" className="mt-3">
            <Form {...form}>
              <form
                onSubmit={(e) => void form.handleSubmit(handleAddRule)(e)}
                className="wintheme-glass-subcard space-y-3 rounded-xl border border-border/75 bg-background/85 p-3.5 dark:bg-background/50"
              >
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FormField
                    control={form.control}
                    name="matchKind"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel className="text-xs">{t("shell.matchKindLabel")}</FormLabel>
                        <FormControl>
                          <ComboBox
                            options={kindOptions}
                            value={field.value}
                            onChange={(val) => val && field.onChange(val)}
                            allowDeselect={false}
                            className="w-full"
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />

                  <FormField
                    control={form.control}
                    name="displayName"
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel className="text-xs">{t("shell.displayNameLabel")}</FormLabel>
                        <FormControl>
                          <Input {...field} placeholder="Blender / Adobe Premiere" />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                </div>

                <FormField
                  control={form.control}
                  name="pattern"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel className="text-xs">{t("shell.patternLabel")}</FormLabel>
                      <div className="flex gap-2">
                        <FormControl>
                          <Input
                            {...field}
                            placeholder={t("shell.patternPlaceholder")}
                            className="flex-1 font-mono text-xs"
                          />
                        </FormControl>
                        <Button
                          type="button"
                          variant="outline"
                          onClick={() => void handleBrowseExe()}
                          className="gap-1.5 rounded-xl text-xs"
                        >
                          <Icon icon="lucide:folder-open" className="size-3.5" />
                          <span>{t("shell.browseExeBtn")}</span>
                        </Button>
                      </div>
                      <FormMessage />
                    </FormItem>
                  )}
                />

                <FormField
                  control={form.control}
                  name="reason"
                  render={({ field }) => (
                    <FormItem>
                      <FormLabel className="text-xs">{t("shell.reasonLabel")}</FormLabel>
                      <FormControl>
                        <Input {...field} />
                      </FormControl>
                      <FormMessage />
                    </FormItem>
                  )}
                />

                <div className="flex justify-end pt-1">
                  <Button
                    type="submit"
                    disabled={busy}
                    className="gap-1.5 rounded-xl text-xs"
                  >
                    <Icon icon="lucide:plus" className="size-3.5" />
                    <span>{t("shell.addRuleBtn")}</span>
                  </Button>
                </div>
              </form>
            </Form>
          </TabsContent>
        </Tabs>
      </div>
    </Modal>
  );
};
