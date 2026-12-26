import { useState, type ReactNode } from "react";
import { ArrowLeft, FolderOpen, Loader2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { AddPicture } from "@/components/AddPicture";
import { AppUpdateBanner, AppUpdateProvider } from "@/components/AppUpdate";
import { Characters } from "@/components/Characters";
import { ConfirmProvider } from "@/components/Confirm";
import { enlarger, Welcome } from "@/components/Enlarger";
import { finder } from "@/components/Finder";
import { Display } from "@/components/Display";
import { Motion } from "@/components/Motion";
import { Photo } from "@/components/Photo";
import { SettingsPanel } from "@/components/SettingsPanel";
import { Wallpapers } from "@/components/Wallpapers";
import { nextRevision } from "@/lib/backend";
import { ProjectProvider, useProject } from "@/project/ProjectContext";
import { useSettings } from "@/settings/SettingsContext";
import { Button } from "@/shadcn/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shadcn/ui/tabs";

export default function App() {
  return (
    <AppUpdateProvider>
      <ConfirmProvider>
        <enlarger.Provider>
          <finder.Provider>
            <ProjectProvider>
              <Window />
            </ProjectProvider>
          </finder.Provider>
        </enlarger.Provider>
      </ConfirmProvider>
    </AppUpdateProvider>
  );
}

function Window() {
  const { library, overview } = useProject();
  const { settings } = useSettings();
  const { info, loading } = enlarger.use();
  if (overview) return <Editor key={overview.root} />;
  if (loading) return null;
  if (info && !info.ready && !settings.enlargerSkipped) {
    return (
      <div className="flex h-dvh flex-col select-none">
        <Header>
          <h1 className="font-medium">Wallpaper Scene Editor</h1>
        </Header>
        <main className="min-h-0 flex-1">
          <Welcome />
        </main>
      </div>
    );
  }
  return (
    <div className="flex h-dvh flex-col select-none">
      <Header />
      <main className="min-h-0 flex-1">{library ? <Wallpapers /> : <NoFolder />}</main>
    </div>
  );
}

function Header({ children }: { children?: ReactNode }) {
  const { t } = useTranslation();
  return (
    <>
      <header className="flex h-14 shrink-0 items-center justify-between gap-3 border-b px-4">
        {children ?? <h1 className="font-medium">{t("wallpapers.title")}</h1>}
        <SettingsPanel />
      </header>
      <AppUpdateBanner />
    </>
  );
}

/** One wallpaper. */
function Editor() {
  const { t } = useTranslation();
  const { overview, error, closeWallpaper } = useProject();
  const [selected, setSelected] = useState<string | null>(null);
  const [saves, setSaves] = useState(nextRevision);
  const [tab, setTab] = useState("add");

  return (
    <Tabs value={tab} onValueChange={(next) => setTab(String(next))} className="h-dvh gap-0 select-none">
      <Header>
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <Button variant="ghost" onClick={() => void closeWallpaper()}>
            <ArrowLeft /> {t("wallpapers.title")}
          </Button>
          <h1 className="truncate font-medium">{overview?.title}</h1>
        </div>
        <TabsList>
          <TabsTrigger value="add">{t("tabs.add")}</TabsTrigger>
          <TabsTrigger value="characters">{t("tabs.characters")}</TabsTrigger>
          <TabsTrigger value="motion">{t("tabs.motion")}</TabsTrigger>
          <TabsTrigger value="display">{t("tabs.display")}</TabsTrigger>
          <TabsTrigger value="photo">{t("tabs.photo")}</TabsTrigger>
        </TabsList>
      </Header>
      {error && (
        <p className="border-b bg-destructive/10 px-4 py-2 text-sm text-destructive select-text">{error}</p>
      )}
      <main className="min-h-0 flex-1">
        {/* All stay alive, so switching tabs does not lose unfinished work */}
        <TabsContent value="add" keepMounted className="h-full data-hidden:hidden">
          <AddPicture onAdded={setSelected} onDropped={() => setTab("add")} />
        </TabsContent>
        <TabsContent value="characters" keepMounted className="h-full data-hidden:hidden">
          <Characters
            selectedKey={selected}
            onSelect={setSelected}
            saves={saves}
            onSaved={() => setSaves(nextRevision())}
          />
        </TabsContent>
        <TabsContent value="motion" keepMounted className="h-full data-hidden:hidden">
          <Motion selectedKey={selected} saves={saves} active={tab === "motion"} />
        </TabsContent>
        <TabsContent value="display" keepMounted className="h-full data-hidden:hidden">
          <Display saves={saves} active={tab === "display"} />
        </TabsContent>
        <TabsContent value="photo" keepMounted className="h-full data-hidden:hidden">
          <Photo selectedKey={selected} saves={saves} active={tab === "photo"} />
        </TabsContent>
      </main>
    </Tabs>
  );
}

function NoFolder() {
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
