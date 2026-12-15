// #2341 T017 (FR-011): the refusals a project's tracker setting answers an issue or ticket read with,
// and their text in English and Polish; each names the project's *Issue tracker* setting to fix.
export const TRACKER_REFUSALS: readonly (readonly [reason: string, en: string, pl: string])[] = [
  [
    "tracker_none",
    "This project's issue tracker is set to None. Choose one in the project's settings, Issue tracker.",
    "Ten projekt nie korzysta z żadnego systemu zgłoszeń. Wybierz go w ustawieniach projektu, w sekcji System zgłoszeń.",
  ],
  [
    "tracker_other",
    "This project uses a different issue tracker. Change it in the project's settings, Issue tracker.",
    "Ten projekt korzysta z innego systemu zgłoszeń. Zmień go w ustawieniach projektu, w sekcji System zgłoszeń.",
  ],
  [
    "no_github_repository",
    "This project has no GitHub repository to read issues from. Enter one in the project's settings, Issue tracker.",
    "Ten projekt nie ma repozytorium GitHub, z którego można czytać zgłoszenia. Podaj je w ustawieniach projektu, w sekcji System zgłoszeń.",
  ],
  [
    "github_repository_forbidden",
    "The project's GitHub token cannot read the repository set for its issues. Change the repository in the project's settings, Issue tracker.",
    "Token GitHub projektu nie ma dostępu do repozytorium ustawionego dla jego zgłoszeń. Zmień repozytorium w ustawieniach projektu, w sekcji System zgłoszeń.",
  ],
];
