import { useEffect, useRef, useState } from "react";
import {
  type Cleaned_Serialize as Cleaned,
  type CleanRequest_Deserialize as CleanRequest,
  commands,
} from "../../bindings";
import { useStore } from "../../state/store";

const debounceMs = 250;

/** The cleaned result for a request, refreshed shortly after it stops changing. */
export function useCleaned(request: CleanRequest, hasContent: boolean) {
  const showError = useStore((state) => state.showError);
  const [cleaned, setCleaned] = useState<Cleaned | null>(null);
  const latest = useRef(0);
  const key = JSON.stringify(request);

  // biome-ignore lint/correctness/useExhaustiveDependencies: `key` stands for `request`.
  useEffect(() => {
    const id = ++latest.current;
    if (!hasContent) {
      setCleaned(null);
      return;
    }
    const timer = setTimeout(async () => {
      const result = await commands.cleanInput(request);
      if (id !== latest.current) return;
      if (result.status === "ok") setCleaned(result.data);
      else showError(result.error.message);
    }, debounceMs);
    return () => clearTimeout(timer);
  }, [key, hasContent, showError]);

  return cleaned;
}
