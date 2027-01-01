# Subgraphs with a direction

```mermaid
flowchart TD
  Start --> one --> two
  subgraph one
    direction LR
    A[Take] --> B[Cut]
  end
  subgraph two
    direction RL
    D[Mix] --> E[Bake]
  end
```

After it.
