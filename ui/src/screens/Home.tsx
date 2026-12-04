import { useEffect, useState } from "react";
import { type CategoryInfo, commands } from "../bindings";
import CategoryCard from "../components/CategoryCard";
import Grid from "../components/Grid";
import Icon from "../components/Icon";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./Home.module.css";

export default function Home() {
  const [categories, setCategories] = useState<CategoryInfo[]>([]);
  const pickFiles = useStore((state) => state.pickFiles);
  const navigate = useStore((state) => state.navigate);

  useEffect(() => {
    void commands.listFamilies().then(setCategories);
  }, []);

  return (
    <div className={styles.home}>
      <button
        type="button"
        className={styles.dropArea}
        onClick={() => void pickFiles()}
      >
        <span className={styles.dropChip}>
          <Icon name="Upload" size={26} />
        </span>
        <span className={styles.dropTitle}>{strings.dropArea}</span>
        <span className={styles.dropHint}>{strings.dropAreaHint}</span>
      </button>
      <CategoryCard
        featured
        icon="ClipboardPaste"
        label={strings.cleanPaste}
        description={strings.cleanPasteSummary}
        onClick={() => navigate("cleanPaste")}
      />
      <Grid
        label={strings.categories}
        layout="categories"
        items={categories}
        itemKey={(category) => category.id}
        renderItem={({ label, icon, description, extensions }, focus) => (
          <CategoryCard
            icon={icon}
            label={label}
            description={description}
            onClick={() => void pickFiles({ name: label, extensions })}
            focus={focus}
          />
        )}
      />
    </div>
  );
}
