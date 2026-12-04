DO $$
DECLARE
  matches text[];
BEGIN
  SELECT array_agg(title) INTO matches
  FROM documents
  WHERE similarity(lower(unaccent(title)), 'hotel') >= 0.9;

  IF matches IS DISTINCT FROM ARRAY['Hôtel'] THEN
    RAISE EXCEPTION 'expected the stored Hôtel row, got %', matches;
  END IF;
END
$$;
