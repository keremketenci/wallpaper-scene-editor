import { createDownload } from "@/components/Download";
import { backend } from "@/lib/backend";

/** Finds where a character moves, see find.rs. */
export const finder = createDownload("finder", backend.finderInfo, backend.installFinder);
