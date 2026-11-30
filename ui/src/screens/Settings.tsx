import { useEffect } from "react";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./Settings.module.css";
import { settingGroups } from "./settings/fields";
import SettingField from "./settings/SettingField";

export default function Settings() {
  const settings = useStore((state) => state.settings);
  const loadSettings = useStore((state) => state.loadSettings);
  const updateSetting = useStore((state) => state.updateSetting);

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  return (
    <section className={styles.settings}>
      <h2>{strings.settings}</h2>
      {settings &&
        settingGroups.map((group) => (
          <section key={group.title} className={styles.group}>
            <h3>{group.title}</h3>
            {group.fields.map((field) => (
              <SettingField
                key={field.key}
                field={field}
                settings={settings}
                onChange={updateSetting}
              />
            ))}
          </section>
        ))}
    </section>
  );
}
