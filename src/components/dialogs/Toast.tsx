import type { LibraryModel } from "../../hooks/useLibrary";

export function Toast({ app }: { app: LibraryModel }) {
  const { toast, setToast } = app;
  return (
    <>
      {toast ? (
        <div
          className="toast"
          role="status"
          onClick={() => setToast(null)}
          onKeyDown={(event) => {
            if (event.key === "Enter" || event.key === " ") {
              event.preventDefault();
              setToast(null);
            }
          }}
          tabIndex={0}
        >
          {toast}
        </div>
      ) : null}
    </>
  );
}
