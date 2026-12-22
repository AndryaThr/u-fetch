import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** Compose des noms de classes ; la dernière classe d'un même groupe l'emporte. */
export const cn = (...classes: ClassValue[]) => twMerge(clsx(classes));
