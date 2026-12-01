import type { Job_Serialize } from "../bindings";

export function job(
  id: number,
  rest: Partial<Job_Serialize> = {},
): Job_Serialize {
  return {
    id,
    operationId: "compress",
    operationLabel: "Compress",
    inputs: [`/files/input-${id}.txt`],
    options: {},
    status: "queued",
    progress: null,
    stage: null,
    passwordPrompt: null,
    confirmPrompt: null,
    output: null,
    error: null,
    ...rest,
  };
}
