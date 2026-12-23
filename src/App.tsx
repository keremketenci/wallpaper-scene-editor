import { useState } from "react";
import { FolderOpen, Loader2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { AddPicture } from "@/components/AddPicture";
import { AppUpdateBanner, AppUpdateProvider } from "@/components/AppUpdate";
import { Characters } from "@/components/Characters";
import { ConfirmProvider } from "@/components/Confirm";
import { SettingsPanel } from "@/components/SettingsPanel";
import { ProjectProvider, useProject } from "@/project/ProjectContext";
import { Button } from "@/shadcn/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shadcn/ui/tabs";

export default function App() {
  return (
    <AppUpdateProvider>
      <ConfirmProvider>
        <ProjectProvider>
          <Window />
        </ProjectProvider>
      </ConfirmProvider>
    </AppUpdateProvider>
  );
}

function Window() {
  const { t } = useTranslation();
  const { overview, error } = useProject();
  const [selected, setSelected] = useState<string | null>(null);
  const warning = error ?? (overview && !overview.canEnlarge ? t("problems.noEsrgan") : null);

  return (
    <Tabs defaultValue="add" className="h-dvh gap-0 select-none">
      <header className="flex h-14 shrink-0 items-center justify-between border-b px-4">
        {overview ? (
          <TabsList>
            <TabsTrigger value="add">{t("tabs.add")}</TabsTrigger>
            <TabsTrigger value="characters">{t("tabs.characters")}</TabsTrigger>
          </TabsList>
        ) : (
          <span />
        )}
        <SettingsPanel />
      </header>
      <AppUpdateBanner />
      {overview && warning && (
        <p className="border-b bg-destructive/10 px-4 py-2 text-sm text-destructive select-text">{warning}</p>
      )}
      <main className="min-h-0 flex-1">
        {overview ? (
          <>
            {/* Both stay alive, so switching tabs does not lose unfinished work */}
            <TabsContent value="add" keepMounted className="h-full data-hidden:hidden">
              <AddPicture onAdded={setSelected} />
            </TabsContent>
            <TabsContent value="characters" keepMounted className="h-full data-hidden:hidden">
              <Characters selectedKey={selected} onSelect={setSelected} />
            </TabsContent>
          </>
        ) : (
          <NoProject />
        )}
      </main>
    </Tabs>
  );
}

function NoProject() {
  const { t } = useTranslation();
  const { loading, error, chooseFolder } = useProject();
  if (loading) {
    return (
      <div className="flex h-full items-center justify-center">
        <Loader2 className="size-6 animate-spin text-muted-foreground" />
      </div>
    );
  }
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 p-8 text-center">
      <h1 className="text-lg font-medium">{t("project.none")}</h1>
      <p className="max-w-md text-sm text-muted-foreground">{t("project.noneText")}</p>
      {error && <p className="max-w-md text-sm text-destructive">{error}</p>}
      <Button size="lg" onClick={() => void chooseFolder()}>
        <FolderOpen /> {t("project.choose")}
      </Button>
    </div>
  );
}
