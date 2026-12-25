def split(cents, people):
    share, extra = divmod(cents, people)
    return [share + (i >= people - extra) for i in range(people)]
