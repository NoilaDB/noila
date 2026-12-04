// Adapted from shadcn/ui (MIT License, Copyright (c) 2023 shadcn), see NOTICE.
// Changes: a doc comment and an explicit return type.

import { type ClassValue, clsx } from "clsx";
import { twMerge } from "tailwind-merge";

/** Joins class names and resolves conflicting Tailwind classes (the last one wins). */
export function cn(...inputs: ClassValue[]): string {
  return twMerge(clsx(inputs));
}
