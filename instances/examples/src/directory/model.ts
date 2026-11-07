import { computed, ref } from 'vue'

export interface Collection {
  id: string
  name: string
  description: string
}

export function useDirectory(empty: boolean) {
  const entries = ref<Collection[]>(
    empty
      ? []
      : [
          { id: 'personal', name: 'Личное', description: 'Заметки, идеи и повседневные дела.' },
          { id: 'work', name: 'Работа', description: 'Проекты, встречи и принятые решения.' },
          { id: 'travel', name: 'Путешествия и места, куда хочется вернуться', description: 'Маршруты, адреса и впечатления.' },
        ],
  )
  const query = ref('')
  const selectedId = ref<string | null>(null)
  const selected = computed(() => entries.value.find((entry) => entry.id === selectedId.value))
  const filtered = computed(() =>
    entries.value.filter((entry) =>
      `${entry.name} ${entry.description}`.toLocaleLowerCase('ru').includes(query.value.trim().toLocaleLowerCase('ru')),
    ),
  )
  function save(value: Collection) {
    const index = entries.value.findIndex((entry) => entry.id === value.id)
    if (index >= 0 && value.name.trim()) entries.value[index] = { ...value, name: value.name.trim(), description: value.description.trim() }
  }
  return { entries, query, selectedId, selected, filtered, save }
}
