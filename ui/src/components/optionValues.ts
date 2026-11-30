import type {
  OperationDescriptor_Serialize,
  OptionField_Serialize,
  OptionValue,
  OptionValues,
} from "../bindings";
export type FieldValues = Partial<Record<string, OptionValue>>;
/** The fields the options panel renders; editor fields belong to the editors. */
export function panelFields(descriptor: OperationDescriptor_Serialize) {
  return descriptor.options.filter((field) => field.kind.type !== "edit");
}
function emptyValue(
  field: OptionField_Serialize,
  fileCount: number,
): OptionValue | undefined {
  switch (field.kind.type) {
    case "select":
      return field.kind.choices[0]
        ? { kind: "text", value: field.kind.choices[0].value }
        : undefined;
    case "toggle":
      return { kind: "bool", value: false };
    case "color":
      return { kind: "text", value: "#000000" };
    case "order":
      return { kind: "order", value: [...Array(fileCount).keys()] };
    default:
      return undefined;
  }
}
export function initialValues(
  fields: OptionField_Serialize[],
  fileCount: number,
): FieldValues {
  return Object.fromEntries(
    fields.map((field) => [
      field.key,
      field.default ?? emptyValue(field, fileCount),
    ]),
  );
}
function sameValue(a: OptionValue | undefined, b: OptionValue) {
  return (
    a?.kind === b.kind && JSON.stringify(a.value) === JSON.stringify(b.value)
  );
}
export function isVisible(field: OptionField_Serialize, values: FieldValues) {
  return (
    !field.visibleIf ||
    sameValue(values[field.visibleIf.key], field.visibleIf.equals)
  );
}
export function submittedValues(
  fields: OptionField_Serialize[],
  values: FieldValues,
): OptionValues {
  const submitted: OptionValues = {};
  for (const field of fields) {
    const value = values[field.key];
    if (value && isVisible(field, values)) submitted[field.key] = value;
  }
  return submitted;
}
