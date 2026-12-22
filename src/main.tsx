import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { DesktopApp } from "./ui/app";
import { syncSystemTheme } from "./lib/theme";
import { logUncaughtErrors, rootErrorOptions } from "./lib/ipc";

const root = document.getElementById("root");
if (!root) throw new Error("Missing application root");
syncSystemTheme(document.documentElement, window.matchMedia("(prefers-color-scheme: dark)"));
logUncaughtErrors(window);
createRoot(root, rootErrorOptions).render(<StrictMode><DesktopApp /></StrictMode>);
