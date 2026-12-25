def split(cents, people):
    share, extra = divmod(cents, people)
    return [share + (i < extra) for i in range(people)]
