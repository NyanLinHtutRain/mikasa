import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useId, useState } from "react";
import { type AboutInfo, commands } from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./About.module.css";

const licenseUrl = "https://www.gnu.org/licenses/gpl-3.0.html";

export default function About() {
  const [about, setAbout] = useState<AboutInfo | null>(null);
  const showError = useStore((state) => state.showError);
  const noticesId = useId();

  useEffect(() => {
    void commands.aboutInfo().then(setAbout);
  }, []);

  function open(url: string) {
    openUrl(url).catch(() => showError(strings.linkFailed));
  }

  if (!about) return null;
  return (
    <section className={styles.about}>
      <h2>{strings.appName}</h2>
      <p>{strings.version(about.version)}</p>
      <p>{strings.licenseNote}</p>
      <div className={styles.links}>
        <button
          type="button"
          className={styles.link}
          onClick={() => open(licenseUrl)}
        >
          {strings.license}
        </button>
        <button
          type="button"
          className={styles.link}
          onClick={() => open(about.repository)}
        >
          {strings.projectPage}
        </button>
      </div>
      <section aria-labelledby={noticesId}>
        <h3 id={noticesId}>{strings.thirdPartyNotices}</h3>
        <pre className={styles.notices}>{about.notices}</pre>
      </section>
    </section>
  );
}
