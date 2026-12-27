/** Copie sans lien réactif, donc envoyable à Rust ou gardable telle quelle. */
export const plain = <T>(value: T): T => JSON.parse(JSON.stringify(value));

/** Exécute `job` sans jamais en lancer deux, et rejoue la dernière demande :
 * pendant un glisser, les états intermédiaires sont sautés plutôt que mis en
 * file. */
export function coalesced(job: () => Promise<void>) {
  let running = false;
  let again = false;
  return async function run() {
    if (running) {
      again = true;
      return;
    }
    running = true;
    try {
      do {
        again = false;
        await job();
      } while (again);
    } finally {
      running = false;
    }
  };
}
