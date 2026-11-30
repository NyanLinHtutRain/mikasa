import type { ListedOperation_Serialize, OperationGroup } from "../bindings";
import { strings } from "../strings";
import Grid from "./Grid";
import styles from "./OperationGroups.module.css";
import Tile from "./Tile";

const groups: { group: OperationGroup; label: string }[] = [
  { group: "convert", label: strings.convertTo },
  { group: "tools", label: strings.tools },
];
type Props = {
  operations: ListedOperation_Serialize[];
  onActivate: (listed: ListedOperation_Serialize, tile: HTMLElement) => void;
};
export default function OperationGroups({ operations, onActivate }: Props) {
  return groups.map(({ group, label }) => {
    const items = operations.filter(
      (listed) => listed.descriptor.group === group,
    );
    if (items.length === 0) return null;
    return (
      <section key={group} className={styles.group}>
        <h2 className={styles.title}>{label}</h2>
        <Grid
          label={label}
          items={items}
          itemKey={(listed) => listed.descriptor.id}
          renderItem={(listed, focus) => (
            <Tile
              icon={listed.descriptor.icon}
              label={listed.descriptor.label}
              onClick={(event) => onActivate(listed, event.currentTarget)}
              focus={focus}
            />
          )}
        />
      </section>
    );
  });
}
