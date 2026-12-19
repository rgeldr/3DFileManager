export function filtersActive(input: {
  query: string;
  creator: string;
  selectedTypeIds: readonly string[];
  selectedTagIds: readonly number[];
  printFilter?: string;
}): boolean {
  return (
    input.query !== "" ||
    input.creator !== "" ||
    input.selectedTypeIds.length > 0 ||
    input.selectedTagIds.length > 0 ||
    Boolean(input.printFilter && input.printFilter !== "all")
  );
}
