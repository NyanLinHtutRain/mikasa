import type {
  ActionDescriptor,
  ActionId,
  ListedOperation_Serialize,
  OperationGroup,
} from "../bindings";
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
  actions: ActionDescriptor[];
  onActivate: (listed: ListedOperation_Serialize, tile: HTMLElement) => void;
  onAction: (id: ActionId) => void;
};
export default function OperationGroups({
  operations,
  actions,
  onActivate,
  onAction,
}: Props) {
  const operationGroups = groups.map(({ group, label }) => {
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
  return (
    <>
      {operationGroups}
      {actions.length > 0 && (
        <section className={styles.group}>
          <h2 className={styles.title}>{strings.actions}</h2>
          <Grid
            label={strings.actions}
            items={actions}
            itemKey={(action) => action.id}
            renderItem={(action, focus) => (
              <Tile
                icon={action.icon}
                label={action.label}
                onClick={() => onAction(action.id)}
                focus={focus}
              />
            )}
          />
        </section>
      )}
    </>
  );
}
