import { strings } from "../strings";
import styles from "./Home.module.css";

export default function Home() {
  return (
    <main className={styles.home}>
      <h1 className={styles.title}>{strings.appName}</h1>
    </main>
  );
}
