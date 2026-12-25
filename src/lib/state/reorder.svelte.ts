/** Bir listenin satırlarını sürükleyerek sıralar. Klavye için aynı işlem satır menüsünde de bulunur. */
export class Reorder {
  #from = $state<number | null>(null);
  #over = $state<number | null>(null);
  #move: (from: number, to: number) => void;

  constructor(move: (from: number, to: number) => void) {
    this.#move = move;
  }

  /** Bırakılacak yeri gösteren çizginin satırın hangi kenarında duracağı. */
  edge(index: number): "above" | "below" | undefined {
    if (this.#from === null || this.#over !== index || this.#from === index) return undefined;
    return index > this.#from ? "below" : "above";
  }

  handlers(index: number) {
    return {
      draggable: true,
      ondragstart: (event: DragEvent) => {
        this.#from = index;
        if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
      },
      ondragover: (event: DragEvent) => {
        if (this.#from === null) return;
        event.preventDefault();
        this.#over = index;
      },
      ondrop: (event: DragEvent) => {
        event.preventDefault();
        if (this.#from !== null && this.#from !== index) this.#move(this.#from, index);
        this.#reset();
      },
      ondragend: () => this.#reset(),
    };
  }

  #reset() {
    this.#from = null;
    this.#over = null;
  }
}
