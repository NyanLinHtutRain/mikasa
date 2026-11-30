import { type ReactNode, useId, useState } from "react";
import type {
  OptionField_Serialize as Field,
  FileInfo_Serialize,
  OptionValue,
} from "../bindings";
import { strings } from "../strings";
import Icon from "./Icon";
import styles from "./OptionField.module.css";

type Props = {
  field: Field;
  value: OptionValue | undefined;
  files: FileInfo_Serialize[];
  onChange: (value: OptionValue | undefined) => void;
};
const sizeUnits = [
  { label: strings.kilobytes, bytes: 1024 },
  { label: strings.megabytes, bytes: 1024 * 1024 },
];
function textOf(value: OptionValue | undefined) {
  return value?.kind === "text" ? value.value : "";
}
function numberOf(value: OptionValue | undefined) {
  return value?.kind === "number" || value?.kind === "bytes"
    ? value.value
    : null;
}
function text(value: string): OptionValue {
  return { kind: "text", value };
}
function number(input: HTMLInputElement): number | null {
  return input.value === "" ? null : input.valueAsNumber;
}
type LabelledProps = { id: string; label: string; children: ReactNode };
function Labelled({ id, label, children }: LabelledProps) {
  return (
    <div className={styles.field}>
      <label htmlFor={id}>{label}</label>
      {children}
    </div>
  );
}
export default function OptionField({ field, value, files, onChange }: Props) {
  const { kind, label } = field;
  const id = useId();
  switch (kind.type) {
    case "select":
      return (
        <Labelled id={id} label={label}>
          <select
            id={id}
            value={textOf(value)}
            onChange={(event) => onChange(text(event.target.value))}
          >
            {kind.choices.map((choice) => (
              <option key={choice.value} value={choice.value}>
                {choice.label}
              </option>
            ))}
          </select>
        </Labelled>
      );
    case "number":
      return (
        <Labelled id={id} label={label}>
          <span className={styles.row}>
            <input
              id={id}
              type="number"
              min={kind.min ?? undefined}
              max={kind.max ?? undefined}
              step={kind.step ?? undefined}
              value={numberOf(value) ?? ""}
              onChange={(event) => {
                const next = number(event.target);
                onChange(
                  next === null ? undefined : { kind: "number", value: next },
                );
              }}
            />
            {kind.unit && <span>{kind.unit}</span>}
          </span>
        </Labelled>
      );
    case "toggle": {
      const checked = value?.kind === "bool" && value.value;
      return (
        <label className={styles.toggle}>
          <input
            type="checkbox"
            role="switch"
            aria-checked={checked}
            checked={checked}
            onChange={(event) =>
              onChange({ kind: "bool", value: event.target.checked })
            }
          />
          <span>{label}</span>
        </label>
      );
    }
    case "text":
    case "pageRanges":
    case "password":
    case "color":
      return (
        <Labelled id={id} label={label}>
          <input
            id={id}
            type={
              kind.type === "password" || kind.type === "color"
                ? kind.type
                : "text"
            }
            value={textOf(value)}
            onChange={(event) => onChange(text(event.target.value))}
          />
        </Labelled>
      );
    case "fileSize":
      return (
        <FileSize label={label} bytes={numberOf(value)} onChange={onChange} />
      );
    case "order":
      return (
        <Order
          label={label}
          order={value?.kind === "order" ? value.value : []}
          files={files}
          onChange={onChange}
        />
      );
    case "edit":
      return null;
  }
}
type FileSizeProps = {
  label: string;
  bytes: number | null;
  onChange: (value: OptionValue | undefined) => void;
};
function FileSize({ label, bytes, onChange }: FileSizeProps) {
  const id = useId();
  const [unit, setUnit] = useState(() =>
    bytes && bytes % sizeUnits[1].bytes === 0 ? sizeUnits[1] : sizeUnits[0],
  );
  const toBytes = (amount: number | null, size: number) =>
    onChange(
      amount === null
        ? undefined
        : { kind: "bytes", value: Math.round(amount * size) },
    );
  return (
    <Labelled id={id} label={label}>
      <span className={styles.row}>
        <input
          id={id}
          type="number"
          min={0}
          value={bytes === null ? "" : bytes / unit.bytes}
          onChange={(event) => toBytes(number(event.target), unit.bytes)}
        />
        <select
          aria-label={strings.sizeUnit(label)}
          value={unit.label}
          onChange={(event) => {
            const next =
              sizeUnits.find((size) => size.label === event.target.value) ??
              unit;
            setUnit(next);
            toBytes(bytes === null ? null : bytes / unit.bytes, next.bytes);
          }}
        >
          {sizeUnits.map((size) => (
            <option key={size.label} value={size.label}>
              {size.label}
            </option>
          ))}
        </select>
      </span>
    </Labelled>
  );
}
type OrderProps = {
  label: string;
  order: number[];
  files: FileInfo_Serialize[];
  onChange: (value: OptionValue) => void;
};
function Order({ label, order, files, onChange }: OrderProps) {
  function move(position: number, offset: number) {
    const next = [...order];
    [next[position], next[position + offset]] = [
      next[position + offset],
      next[position],
    ];
    onChange({ kind: "order", value: next });
  }
  return (
    <fieldset className={styles.order}>
      <legend>{label}</legend>
      <ol>
        {order.map((fileIndex, position) => {
          const name = files[fileIndex]?.name ?? "";
          return (
            <li key={fileIndex}>
              <span>{name}</span>
              <button
                type="button"
                aria-label={strings.moveUp(name)}
                disabled={position === 0}
                onClick={() => move(position, -1)}
              >
                <Icon name="ArrowUp" size={16} />
              </button>
              <button
                type="button"
                aria-label={strings.moveDown(name)}
                disabled={position === order.length - 1}
                onClick={() => move(position, 1)}
              >
                <Icon name="ArrowDown" size={16} />
              </button>
            </li>
          );
        })}
      </ol>
    </fieldset>
  );
}
