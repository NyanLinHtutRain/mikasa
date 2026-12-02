import { useEffect, useRef, useState } from "react";
import type { ActionId, ListedOperation_Serialize } from "../bindings";
import FileList from "../components/FileList";
import OperationGroups from "../components/OperationGroups";
import OptionsPanel from "../components/OptionsPanel";
import { panelFields } from "../components/optionValues";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./Files.module.css";
export default function Files() {
  const files = useStore((state) => state.files);
  const operations = useStore((state) => state.operations);
  const actions = useStore((state) => state.actions);
  const runAction = useStore((state) => state.runAction);
  const loadOperations = useStore((state) => state.loadOperations);
  const startOperation = useStore((state) => state.startOperation);
  const openEditor = useStore((state) => state.openEditor);
  const showError = useStore((state) => state.showError);
  const [selected, setSelected] = useState<ListedOperation_Serialize | null>(
    null,
  );
  const activeTile = useRef<HTMLElement | null>(null);
  useEffect(() => {
    setSelected(null);
    void loadOperations(files);
  }, [files, loadOperations]);
  async function activate(
    listed: ListedOperation_Serialize,
    tile: HTMLElement,
  ) {
    const { descriptor, missingEngines } = listed;
    const ready = missingEngines.length === 0;
    if (ready && descriptor.editor) {
      openEditor(descriptor);
    } else if (ready && panelFields(descriptor).length === 0) {
      const failure = await startOperation(descriptor.id, {});
      if (failure) showError(failure);
    } else {
      activeTile.current = tile;
      setSelected(listed);
    }
  }
  async function act(id: ActionId) {
    const failure = await runAction(id);
    if (failure) showError(failure);
  }
  function closePanel() {
    setSelected(null);
    activeTile.current?.focus();
  }
  return (
    <section aria-label={strings.files} className={styles.files}>
      <FileList />
      <OperationGroups
        operations={operations}
        actions={actions}
        selectedId={selected?.descriptor.id}
        onActivate={activate}
        onAction={act}
      />
      {selected && (
        <OptionsPanel
          key={selected.descriptor.id}
          listed={selected}
          onClose={closePanel}
        />
      )}
    </section>
  );
}
