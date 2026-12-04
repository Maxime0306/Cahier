---
title: Bienvenue & Guide Gemini Hydrogen Low
subject: Exemple
tags:
- guide
- markdown
- gemini
kind: cours
created_at: '2026-12-04T08:00:00+00:00'
updated_at: '2026-12-04T09:18:07+00:00'
---

# Bienvenue dans CoursNote Local

Toutes tes notes sont enregistrées en **vrais fichiers Markdown (`.md`)** dans le dossier `data/notes/<Matière>/` et indexées localement avec SQLite FTS5 pour une recherche instantanée.

**Salut** 

## 1. Exemple de formules LaTeX & Code

La complexité du tri fusion (Merge Sort) vérifie la relation de récurrence :

$$T(n) = 2T\left(\frac{n}{2}\right) + O(n) \implies T(n) = O(n \log n)$$

Et en Python :

```python
def merge_sort(arr: list[int]) -> list[int]:
    if len(arr) <= 1:
        return arr
    mid = len(arr) // 2
    left = merge_sort(arr[:mid])
    right = merge_sort(arr[mid:])
    return merge(left, right)
```

## 2. Comment utiliser l'Atelier Prompt (Gemini 4 Hydrogen Low)

1. **Coche un ou plusieurs cours** dans la colonne de gauche (ou **surligne un passage** et clique sur *✨ Expliquer la sélection*).
2. Choisis tes actions dans le panneau de droite (**Structurer**, **Fiche résumé**, **Expliquer**, **Flashcards**, **QCM**, **Question**).
3. Clique sur **⚡ Générer le prompt complet**, puis **📋 Copier le prompt**.
$$
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
$$

$$
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
$$

$$
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
$$
$x^2 + y^2 = z^2$
```python
# code
```

$$
\sum_{i=1}^{n} i = \frac{n(n+1)}{2}
$$

4. Clique sur **Ouvrir Gemini ↗**, sélectionne **Gemini 4 Hydrogen (Low)** (en chat temporaire si tu veux), et colle avec `Ctrl+V`.
5. Pour les **Flashcards** ou **QCM**, colle la réponse de Gemini dans l'onglet **2. Importer Réponse** pour lancer directement la révision interactive !

## Titre de section

## Titre de section

```python
# code
```

> Définition ou remarque
**texte**
