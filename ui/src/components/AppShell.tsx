import type { ReactNode } from "react";
import logo from "../assets/logo.svg";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./AppShell.module.css";
import DropZone from "./DropZone";
import UpdateBanner from "./UpdateBanner";

export default function AppShell({ children }: { children: ReactNode }) {
  const screen = useStore((state) => state.screen);
  const error = useStore((state) => state.error);
  const navigate = useStore((state) => state.navigate);
  const pickFiles = useStore((state) => state.pickFiles);

  return (
    <div className={styles.shell}>
      <header className={styles.header}>
        {screen !== "home" && (
          <button
            type="button"
            className={styles.button}
            onClick={() => navigate("home")}
          >
            {strings.home}
          </button>
        )}
        <img className={styles.logo} src={logo} alt="" />
        <h1 className={styles.title}>{strings.appName}</h1>
        {screen !== "settings" && (
          <button
            type="button"
            className={styles.button}
            onClick={() => navigate("settings")}
          >
            {strings.settings}
          </button>
        )}
        {screen !== "about" && (
          <button
            type="button"
            className={styles.button}
            onClick={() => navigate("about")}
          >
            {strings.about}
          </button>
        )}
        <button
          type="button"
          className={styles.button}
          onClick={() => pickFiles()}
        >
          {strings.addFiles}
        </button>
      </header>
      {error && (
        <p role="alert" className={styles.error}>
          {error}
        </p>
      )}
      <UpdateBanner />
      <main className={styles.main}>{children}</main>
      <DropZone />
    </div>
  );
}
