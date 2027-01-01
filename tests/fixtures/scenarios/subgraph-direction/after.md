# Subgraphs with a direction

```mermaid
flowchart TD
  Start --> one --> two
  subgraph one
    direction LR
    A[Take] --> B[Cut]
    B --> n1[Serve]
  end
  subgraph two
    direction RL
    D[Mix dough] --> E[Bake]
  end
```

After it.
