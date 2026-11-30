import { useEffect, useState } from "react";
import { commands, type FamilyInfo } from "../bindings";
import Grid from "../components/Grid";
import Tile from "../components/Tile";
import { useStore } from "../state/store";
import { strings } from "../strings";

type HomeTile = {
  id: string;
  label: string;
  icon: string;
  activate: () => void;
};

export default function Home() {
  const [families, setFamilies] = useState<FamilyInfo[]>([]);
  const pickFiles = useStore((state) => state.pickFiles);
  const navigate = useStore((state) => state.navigate);

  useEffect(() => {
    void commands.listFamilies().then(setFamilies);
  }, []);

  const tiles: HomeTile[] = [
    ...families.map(({ family, label, icon, extensions }) => ({
      id: family,
      label,
      icon,
      activate: () => void pickFiles({ name: label, extensions }),
    })),
    {
      id: "cleanPaste",
      label: strings.cleanPaste,
      icon: "ClipboardPaste",
      activate: () => navigate("cleanPaste"),
    },
  ];

  return (
    <Grid
      label={strings.categories}
      items={tiles}
      itemKey={(tile) => tile.id}
      renderItem={(tile, focus) => (
        <Tile
          icon={tile.icon}
          label={tile.label}
          onClick={tile.activate}
          focus={focus}
        />
      )}
    />
  );
}
