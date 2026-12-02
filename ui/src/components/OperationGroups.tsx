import type {
  ActionDescriptor,
  ActionId,
  ListedOperation_Serialize,
  OperationGroup,
} from "../bindings";
import { useStore } from "../state/store";
import { strings } from "../strings";
import ActionButton from "./ActionButton";
import FormatPill from "./FormatPill";
import Grid from "./Grid";
import styles from "./OperationGroups.module.css";
import ToolCard from "./ToolCard";

const groups: { group: OperationGroup; label: string }[] = [
  { group: "convert", label: strings.convertTo },
  { group: "tools", label: strings.tools },
];

type Props = {
  operations: ListedOperation_Serialize[];
  actions: ActionDescriptor[];
  selectedId?: string;
  onActivate: (listed: ListedOperation_Serialize, tile: HTMLElement) => void;
  onAction: (id: ActionId) => void;
};

export default function OperationGroups({
  operations,
  actions,
  selectedId,
  onActivate,
  onAction,
}: Props) {
  const engines = useStore((state) => state.engines);
  const missingLabels = ({ missingEngines }: ListedOperation_Serialize) =>
    missingEngines
      .map((id) => engines.find((engine) => engine.id === id)?.label ?? id)
      .join(", ");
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
          layout={group === "convert" ? "row" : "grid"}
          items={items}
          itemKey={(listed) => listed.descriptor.id}
          renderItem={(listed, focus) =>
            group === "convert" ? (
              <FormatPill
                label={listed.descriptor.label}
                missingEngines={missingLabels(listed)}
                selected={listed.descriptor.id === selectedId}
                onClick={(event) => onActivate(listed, event.currentTarget)}
                focus={focus}
              />
            ) : (
              <ToolCard
                icon={listed.descriptor.icon}
                label={listed.descriptor.label}
                description={listed.descriptor.description}
                missingEngines={missingLabels(listed)}
                selected={listed.descriptor.id === selectedId}
                onClick={(event) => onActivate(listed, event.currentTarget)}
                focus={focus}
              />
            )
          }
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
            layout="row"
            items={actions}
            itemKey={(action) => action.id}
            renderItem={(action, focus) => (
              <ActionButton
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
