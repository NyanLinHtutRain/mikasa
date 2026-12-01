import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import Float from "./components/Float";
import "./styles/global.css";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Float />
    </StrictMode>,
  );
}
